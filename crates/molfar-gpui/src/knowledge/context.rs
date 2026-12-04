use super::Knowledge;
use gpui::Context;
use molfar_core::knowledge::{ConnectionState, knowledge_context};

const DIRTY: &str = "Save or resolve your draft before adding agent context.";
const CHANGED: &str = "The selected draft changed while loading context. Try again.";
const UNSAVED: &str = "This note has no saved revision.";

impl Knowledge {
    pub(super) fn add_to_chat(&mut self, cx: &mut Context<Self>) {
        if self.sending {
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
        self.sending = true;
        self.context_error = None;
        let task = self
            .service
            .update(cx, |service, cx| service.read_note(path.clone(), cx));
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.finish_send(path, remembered, result, cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn finish_send(
        &mut self,
        path: String,
        remembered: String,
        result: Result<molfar_core::knowledge::VaultDocument, String>,
        cx: &mut Context<Self>,
    ) {
        self.sending = false;
        if self.selected.as_deref() != Some(path.as_str()) {
            cx.notify();
            return;
        }
        let document = match result {
            Ok(document) => document,
            Err(error) => {
                self.context_error = Some(error);
                cx.notify();
                return;
            }
        };
        let changed = self.drafts.get(&path).is_none_or(|draft| {
            draft.text != remembered || draft.text != draft.disk || draft.conflict
        });
        if changed {
            self.context_error = Some(CHANGED.into());
            cx.notify();
            return;
        }
        let ConnectionState::Ready(connection) = self.state.clone() else {
            self.context_error = Some(molfar_core::knowledge::NO_VAULT.into());
            cx.notify();
            return;
        };
        self.apply_document(document.clone(), cx);
        match knowledge_context(&connection, &document) {
            Ok(context) => {
                self.context_error = None;
                cx.emit(super::Event::AddToChat(context));
            }
            Err(error) => self.context_error = Some(error),
        }
        cx.notify();
    }
}
