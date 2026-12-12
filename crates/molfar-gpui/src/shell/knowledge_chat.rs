use super::*;

const COMPOSING: &str = "Finish composing before adding the note.";

#[derive(Clone)]
pub(super) struct KnowledgeDestination {
    session: Option<i64>,
    navigation: u64,
    project: String,
    token: u64,
}

#[derive(Clone)]
pub(super) struct KnowledgeHandoff {
    pub(super) reference: String,
    pub(super) note: molfar_core::knowledge::NoteIdentity,
    pub(super) token: u64,
}

impl Shell {
    pub(super) fn capture_knowledge_destination(&mut self) {
        self.knowledge_destination = Some(KnowledgeDestination {
            session: self
                .workspace
                .active
                .filter(|id| self.sessions.contains_key(id)),
            navigation: self.navigation_revision,
            project: self.workspace.project.clone(),
            token: self.knowledge_token,
        });
    }

    pub(super) fn deliver_knowledge(
        &mut self,
        context: &molfar_core::knowledge::KnowledgeContext,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(destination) = self.knowledge_destination.clone() else {
            self.finish_knowledge_delivery(cx);
            return;
        };
        if destination.navigation != self.navigation_revision
            || destination.project != self.workspace.project
            || destination.token != self.knowledge_token
        {
            self.finish_knowledge_delivery(cx);
            return;
        }
        match destination.session {
            Some(session) => self.commit_knowledge(session, context, cx),
            None => self.create_knowledge_session(context, cx),
        }
    }

    fn commit_knowledge(
        &mut self,
        session: i64,
        context: &molfar_core::knowledge::KnowledgeContext,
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
        let note = molfar_core::knowledge::note_identity(context);
        let reference = molfar_core::knowledge::context_reference(context);
        let token = self.knowledge_token;
        let open_knowledge = self.active_app_view == Some(app_views::AppView::Knowledge);
        let task = view.update(cx, |view, cx| {
            view.queue_knowledge(note.clone(), reference, cx)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.knowledge_token != token {
                    view.update(cx, |view, cx| view.forget_knowledge(&note.file, cx));
                    this.finish_knowledge_delivery(cx);
                    return;
                }
                match result {
                    Ok(()) => {
                        this.chat_hidden_off(session, cx);
                        this.pending_composer_focus = Some(session);
                        if open_knowledge
                            && this.active_app_view == Some(app_views::AppView::Knowledge)
                        {
                            this.close_app_view(window, cx);
                        }
                        this.finish_knowledge_delivery(cx);
                    }
                    Err(error) => this.abort_knowledge(error, cx),
                }
            });
        })
        .detach();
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
        let handoff = KnowledgeHandoff {
            reference: molfar_core::knowledge::context_reference(context),
            note: molfar_core::knowledge::note_identity(context),
            token: self
                .knowledge_destination
                .as_ref()
                .map(|destination| destination.token)
                .unwrap_or(self.knowledge_token),
        };
        self.create_session_target_with(
            self.default_choice(),
            false,
            None,
            None,
            Some(handoff),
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

    pub(super) fn cancel_knowledge_delivery(&mut self, cx: &mut Context<Self>) {
        self.knowledge_token = self.knowledge_token.wrapping_add(1);
        self.knowledge_destination = None;
        if let Some(knowledge) = &self.knowledge {
            knowledge.update(cx, |knowledge, cx| knowledge.end_send(cx));
        }
    }

    #[cfg(test)]
    pub(super) fn hold_session_creates(&mut self) -> async_channel::Sender<()> {
        let (sender, receiver) = async_channel::bounded(8);
        self.session_create_gate = Some(receiver);
        sender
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
}
