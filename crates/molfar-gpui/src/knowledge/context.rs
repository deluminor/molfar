use super::Knowledge;
use gpui::Context;
use molfar_core::knowledge::{ConnectionState, knowledge_context};

const DIRTY: &str = "Save or resolve your draft before adding agent context.";
const CHANGED: &str = "The selected draft changed while loading context. Try again.";
const UNSAVED: &str = "This note has no saved revision.";

impl Knowledge {
    pub(super) fn add_to_chat(&mut self, cx: &mut Context<Self>) {
        if !self.panel_open || self.saving || self.sending {
            return;
        }
        let Some(path) = self.selected.clone() else {
            return;
        };
        self.stash(cx);
        let Some(draft) = self.drafts.get(&path) else {
            self.context_error = Some(UNSAVED.into());
            cx.notify();
            return;
        };
        if draft.text != draft.disk || draft.conflict {
            self.context_error = Some(DIRTY.into());
            cx.notify();
            return;
        }
        let remembered = draft.text.clone();
        let generation = self.selection_generation;
        self.sending = true;
        self.context_error = None;
        cx.emit(super::Event::BeginSend);
        let task = self
            .service
            .update(cx, |service, cx| service.read_note(path.clone(), cx));
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.finish_send(path, remembered, generation, result, cx);
            });
        })
        .detach();
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn is_sending(&self) -> bool {
        self.sending
    }

    pub(crate) fn end_send(&mut self, cx: &mut Context<Self>) {
        if self.sending {
            self.sending = false;
            cx.notify();
        }
    }

    pub(crate) fn fail_send(&mut self, message: String, cx: &mut Context<Self>) {
        self.sending = false;
        self.context_error = Some(message);
        cx.notify();
    }

    fn finish_send(
        &mut self,
        path: String,
        remembered: String,
        generation: u64,
        result: Result<molfar_core::knowledge::VaultDocument, String>,
        cx: &mut Context<Self>,
    ) {
        if self.selection_generation != generation
            || self.selected.as_deref() != Some(path.as_str())
        {
            self.sending = false;
            cx.notify();
            return;
        }
        let document = match result {
            Ok(document) => document,
            Err(error) => {
                self.fail_send(error, cx);
                return;
            }
        };
        let changed = self.drafts.get(&path).is_none_or(|draft| {
            draft.text != remembered || draft.text != draft.disk || draft.conflict
        });
        if changed {
            self.fail_send(CHANGED.into(), cx);
            return;
        }
        let ConnectionState::Ready(connection) = self.state.clone() else {
            self.fail_send(molfar_core::knowledge::NO_VAULT.into(), cx);
            return;
        };
        self.apply_document(document.clone(), cx);
        match knowledge_context(&connection, &document) {
            Ok(context) => {
                self.context_error = None;
                cx.emit(super::Event::AddToChat(context));
            }
            Err(error) => self.fail_send(error, cx),
        }
        cx.notify();
    }
}
