use super::session_loading;
use super::*;
use std::path::PathBuf;

impl Shell {
    pub(super) fn knowledge_to_chat(
        &mut self,
        context: &molfar_core::knowledge::KnowledgeContext,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let reference = molfar_core::knowledge::context_reference(context);
        let marker = reference
            .lines()
            .find(|line| line.starts_with("File: "))
            .map(str::to_owned);
        if let Some(id) = self.workspace.active {
            self.close_app_view(window, cx);
            let present = marker.as_ref().is_some_and(|line| {
                self.ensure_session(id, cx).is_some_and(|view| {
                    view.read(cx).input.read(cx).content.contains(line.as_str())
                })
            });
            if !present {
                self.add_to_chat(id, &reference, cx);
            }
            if let Some(view) = self.sessions.get(&id).cloned() {
                view.update(cx, |view, cx| {
                    view.add_attachments(vec![context.file_path.clone()], cx);
                });
            }
        } else {
            self.create_session_target_with(
                self.default_choice(),
                false,
                None,
                Some(reference),
                vec![context.file_path.clone()],
                cx,
            );
        }
    }

    pub(super) fn knowledge_window_activated(&mut self, cx: &mut Context<Self>) {
        if self.active_app_view != Some(app_views::AppView::Knowledge) {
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
                        if let Some(draft) = &draft {
                            this.add_to_chat(id, draft, cx);
                        }
                        if !attachments.is_empty()
                            && let Some(view) = this.sessions.get(&id).cloned()
                        {
                            view.update(cx, |view, cx| view.add_attachments(attachments, cx));
                        }
                        // A pending blank belongs to the copy that requested it;
                        // navigation to another copy must never redirect that request.
                        if this.workspace.project != cwd
                            || this.worktree_focus.get(&cwd).map(|focus| &focus.path)
                                != focus.as_ref().map(|focus| &focus.path)
                            || if only_if_empty {
                                this.workspace.active.is_some()
                                    || this.familiar_active(cx)
                                    || this.app_view_open()
                                    || this.settings.is_some()
                            } else {
                                this.navigation_revision != navigation_revision
                            }
                        {
                            this.invalidate_chrome(cx);
                            cx.notify();
                            return;
                        }
                        this.order.retain(|session| *session != id);
                        this.order.insert(0, id);
                        this.activate_session(id, window, cx);
                    }
                    Err(error) => {
                        this.error = Some(error);
                        cx.notify();
                    }
                }
            });
        }));
        cx.notify();
    }
}
