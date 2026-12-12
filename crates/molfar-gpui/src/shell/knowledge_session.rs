use super::knowledge_chat::KnowledgeHandoff;
use super::*;

impl Shell {
    pub(super) fn create_session_target_with(
        &mut self,
        choice: new_chat_choice::NewChatChoice,
        only_if_empty: bool,
        folder: Option<String>,
        draft: Option<String>,
        handoff: Option<KnowledgeHandoff>,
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
            if handoff.is_some() {
                self.finish_knowledge_delivery(cx);
            }
            return;
        }
        let navigation_revision = self.navigation_revision;
        let defaults = session_loading::NewSessionDefaults::read(choice, &cwd, cx);
        #[cfg(test)]
        let gate = self.session_create_gate.clone();
        let work = cx.background_executor().spawn({
            let cwd = cwd.clone();
            let worktree_cwd = copy.as_ref().map(|focus| focus.path.clone());
            async move {
                #[cfg(test)]
                if let Some(gate) = gate {
                    let _ = gate.recv().await;
                }
                defaults.create(&*crate::runtime::locked(&store)?, &cwd, worktree_cwd)
            }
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
                        if handoff
                            .as_ref()
                            .is_some_and(|handoff| handoff.token != this.knowledge_token)
                        {
                            let id = summary.id;
                            let store = this.store.clone();
                            cx.spawn(async move |_, _| {
                                let _ = crate::runtime::locked(&store)
                                    .and_then(|mut store| store.delete(id));
                            })
                            .detach();
                            this.finish_knowledge_delivery(cx);
                            return;
                        }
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
                        if let Some(draft) = &draft {
                            this.add_to_chat(id, draft, cx);
                        }
                        let queued = handoff.as_ref().and_then(|handoff| {
                            this.sessions.get(&id).cloned().map(|view| {
                                let note = handoff.note.clone();
                                let reference = handoff.reference.clone();
                                view.update(cx, |view, cx| {
                                    view.queue_knowledge(note, reference, cx)
                                })
                            })
                        });
                        if departed {
                            this.invalidate_chrome(cx);
                            cx.notify();
                        } else {
                            this.order.retain(|session| *session != id);
                            this.order.insert(0, id);
                            this.activate_session(id, window, cx);
                        }
                        if let Some(task) = queued {
                            cx.spawn(async move |this, cx| {
                                let result = task.await;
                                let _ = this.update(cx, |this, cx| {
                                    if let Err(error) = result {
                                        this.error = Some(error);
                                    }
                                    this.finish_knowledge_delivery(cx);
                                });
                            })
                            .detach();
                        }
                    }
                    Err(error) => {
                        this.error = Some(error);
                        if handoff.is_some() {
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
