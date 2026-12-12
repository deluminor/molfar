use super::*;
use std::path::PathBuf;

const COMPOSING: &str = "Finish composing before adding the note.";

#[derive(Clone)]
pub(super) struct KnowledgeDestination {
    session: Option<i64>,
    navigation: u64,
    project: String,
}

impl Shell {
    pub(super) fn capture_knowledge_destination(&mut self) {
        self.knowledge_destination = Some(KnowledgeDestination {
            session: self.workspace.active,
            navigation: self.navigation_revision,
            project: self.workspace.project.clone(),
        });
    }

    pub(super) fn deliver_knowledge(
        &mut self,
        context: &molfar_core::knowledge::KnowledgeContext,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(destination) = self.knowledge_destination.clone() else {
            self.finish_knowledge_delivery(cx);
            return;
        };
        if destination.navigation != self.navigation_revision
            || destination.project != self.workspace.project
        {
            self.finish_knowledge_delivery(cx);
            return;
        }
        match destination.session {
            Some(session) => self.commit_knowledge(session, context, window, cx),
            None => self.create_knowledge_session(context, cx),
        }
    }

    fn commit_knowledge(
        &mut self,
        session: i64,
        context: &molfar_core::knowledge::KnowledgeContext,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = self.sessions.get(&session).cloned() else {
            self.abort_knowledge("The chat for this note is no longer open.".into(), cx);
            return;
        };
        let input = view.read(cx).input.clone();
        if input.read(cx).is_composing() {
            self.abort_knowledge(COMPOSING.into(), cx);
            return;
        }
        let mut paths = view.read(cx).attachment_paths().to_vec();
        paths.push(context.file_path.clone());
        if let Err(error) = molfar_core::composer::validate_attachments(&paths) {
            self.abort_knowledge(error, cx);
            return;
        }
        let reference = molfar_core::knowledge::context_reference(context);
        let draft =
            molfar_core::knowledge::upsert_reference(input.read(cx).content.as_ref(), &reference);
        input.update(cx, |input, cx| input.set_text(draft, cx));
        view.update(cx, |view, cx| {
            view.commit_file(context.file_path.clone(), cx)
        });
        self.chat_hidden_off(session, cx);
        self.pending_composer_focus = Some(session);
        if self.active_app_view == Some(app_views::AppView::Knowledge) {
            self.close_app_view(window, cx);
        }
        self.finish_knowledge_delivery(cx);
    }

    fn create_knowledge_session(
        &mut self,
        context: &molfar_core::knowledge::KnowledgeContext,
        cx: &mut Context<Self>,
    ) {
        if let Err(error) =
            molfar_core::composer::validate_attachments(std::slice::from_ref(&context.file_path))
        {
            self.abort_knowledge(error, cx);
            return;
        }
        let reference = molfar_core::knowledge::context_reference(context);
        self.knowledge_release = true;
        self.create_session_target_with(
            self.default_choice(),
            false,
            None,
            Some(reference),
            vec![context.file_path.clone()],
            cx,
        );
    }

    fn abort_knowledge(&mut self, message: String, cx: &mut Context<Self>) {
        self.error = Some(message.clone());
        self.knowledge_destination = None;
        if let Some(knowledge) = &self.knowledge {
            knowledge.update(cx, |knowledge, cx| knowledge.fail_send(message, cx));
        }
    }

    pub(super) fn finish_knowledge_delivery(&mut self, cx: &mut Context<Self>) {
        self.knowledge_destination = None;
        if let Some(knowledge) = &self.knowledge {
            knowledge.update(cx, |knowledge, cx| knowledge.end_send(cx));
        }
    }

    pub(super) fn knowledge_window_activated(&mut self, cx: &mut Context<Self>) {
        if self.settings.is_some() || self.active_app_view != Some(app_views::AppView::Knowledge) {
            return;
        }
        if let Some(knowledge) = &self.knowledge {
            knowledge.update(cx, |knowledge, cx| knowledge.auto_refresh(cx));
        }
    }

    pub(super) fn create_session_target_with(
        &mut self,
        choice: new_chat_choice::NewChatChoice,
        only_if_empty: bool,
        folder: Option<String>,
        draft: Option<String>,
        attachments: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let release_knowledge = self.knowledge_release;
        self.knowledge_release = false;
        let store = self.store.clone();
        let cwd = self.workspace.project.clone();
        let focus = self.worktree_focus.get(&cwd).cloned();
        // The project folder as a selected checkout is not a separate worktree.
        let copy = focus.clone().filter(|focus| {
            molfar_core::files::path_key(&focus.path) != molfar_core::files::path_key(&cwd)
        });
        let blank_key = format!(
            "{cwd}\0{}",
            focus.as_ref().map_or("", |focus| focus.path.as_str())
        );
        if only_if_empty && !self.pending_project_blanks.insert(blank_key.clone()) {
            if release_knowledge {
                self.finish_knowledge_delivery(cx);
            }
            return;
        }
        let navigation_revision = self.navigation_revision;
        let defaults = session_loading::NewSessionDefaults::read(choice, &cwd, cx);
        let work = cx.background_executor().spawn({
            let cwd = cwd.clone();
            let worktree_cwd = copy.as_ref().map(|focus| focus.path.clone());
            async move { defaults.create(&*crate::runtime::locked(&store)?, &cwd, worktree_cwd) }
        });
        let previous = self.new_tab_task.take();
        self.new_tab_task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            if let Some(previous) = previous {
                previous.await;
            }
            let _ = this.update_in(cx, |this, window, cx| {
                if only_if_empty {
                    this.pending_project_blanks.remove(&blank_key);
                }
                match result {
                    Ok((summary, settings)) => {
                        let id = summary.id;
                        this.add(summary, cx);
                        if let Some(folder) = &folder {
                            let groups = this.groups.entry(cwd.clone()).or_default();
                            groups.add_to_folder(folder, id);
                            let groups = groups.clone();
                            let project = cwd.clone();
                            this.store_write("save folders", cx, move |store| {
                                store.save_groups(&project, &groups)
                            });
                        }
                        if let Some(view) = this.sessions.get(&id) {
                            view.update(cx, |view, cx| view.seed_new_settings(settings, cx));
                        }
                        this.seed_worktree(id, copy.as_ref(), cx);
                        let departed = this.workspace.project != cwd
                            || this.worktree_focus.get(&cwd).map(|focus| &focus.path)
                                != focus.as_ref().map(|focus| &focus.path)
                            || if only_if_empty {
                                this.workspace.active.is_some()
                                    || this.familiar_active(cx)
                                    || this.app_view_open()
                                    || this.settings.is_some()
                            } else {
                                this.navigation_revision != navigation_revision
                            };
                        if release_knowledge && departed {
                            this.finish_knowledge_delivery(cx);
                            this.invalidate_chrome(cx);
                            cx.notify();
                            return;
                        }
                        if let Some(draft) = &draft {
                            this.add_to_chat(id, draft, cx);
                        }
                        if !attachments.is_empty()
                            && let Some(view) = this.sessions.get(&id).cloned()
                        {
                            view.update(cx, |view, cx| {
                                if release_knowledge {
                                    for path in attachments {
                                        view.commit_file(path, cx);
                                    }
                                } else {
                                    view.add_attachments(attachments, cx);
                                }
                            });
                        }
                        if departed {
                            this.invalidate_chrome(cx);
                            cx.notify();
                            return;
                        }
                        this.order.retain(|session| *session != id);
                        this.order.insert(0, id);
                        this.activate_session(id, window, cx);
                        if release_knowledge {
                            this.finish_knowledge_delivery(cx);
                        }
                    }
                    Err(error) => {
                        this.error = Some(error);
                        if release_knowledge {
                            this.finish_knowledge_delivery(cx);
                        }
                        cx.notify();
                    }
                }
            });
        }));
        cx.notify();
    }
}
