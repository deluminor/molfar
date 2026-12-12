use super::Knowledge;
use gpui::Context;
use molfar_core::knowledge::{ConnectionState, VaultSnapshot};
use std::time::Duration;

pub(super) const VAULT_REFRESH_INTERVAL: Duration = Duration::from_secs(30);

impl Knowledge {
    pub(crate) fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        if !visible {
            self._refresh = None;
            if self.sending {
                self.sending = false;
                self.send_epoch = self.send_epoch.wrapping_add(1);
                cx.emit(super::Event::CancelSend);
            }
            return;
        }
        self.auto_refresh(cx);
        self._refresh = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(VAULT_REFRESH_INTERVAL).await;
                let keep = this.update(cx, |this, cx| {
                    if !this.visible {
                        return false;
                    }
                    this.auto_refresh(cx);
                    true
                });
                if !keep.unwrap_or(false) {
                    break;
                }
            }
        }));
    }

    pub(crate) fn auto_refresh(&mut self, cx: &mut Context<Self>) {
        if !self.visible
            || self.connecting
            || !matches!(self.state, ConnectionState::Ready(_))
            || self.indexing(cx)
            || self.saving
            || self.sending
            || self.applying
        {
            return;
        }
        self.reload_with(true, cx);
    }

    pub(super) fn apply_snapshot(
        &mut self,
        snapshot: VaultSnapshot,
        quiet: bool,
        cx: &mut Context<Self>,
    ) {
        let current = self.service.read(cx).state().clone();
        let ConnectionState::Ready(connection) = &current else {
            return;
        };
        if snapshot.connection.id != connection.id {
            return;
        }
        self.notes = snapshot.notes;
        self.entries = snapshot.entries;
        self.meta = super::types::ScanMeta {
            warnings: snapshot.warnings,
            truncated: snapshot.truncated,
            scanned_at: Some(chrono::Local::now()),
        };
        self.error = None;
        self.rebuild_tree(cx);
        self.refresh_graph(cx);
        let visible = self.visible(cx);
        let path = self.selected.clone();
        let listed = path
            .as_ref()
            .is_some_and(|path| visible.iter().any(|note| &note.path == path));
        let in_notes = path
            .as_ref()
            .is_some_and(|path| self.notes.iter().any(|note| &note.path == path));
        let held = path.as_ref().is_some_and(|path| self.draft_held(path));
        if quiet
            && self.meta.truncated
            && let Some(path) = path.clone().filter(|_| !in_notes && !held)
        {
            self.confirm_kept_note(path, cx);
            return;
        }
        if let Some(path) = path.filter(|_| listed || (quiet && (in_notes || held))) {
            if (listed || (in_notes && !held && self.panel_open)) && !self.note_unchanged(&path, cx)
            {
                self.load_note(path, cx);
            }
            cx.notify();
        } else {
            self.panel_open = false;
            self.selected = None;
            self.prepared.clear();
            self.show_preview(None, Vec::new());
            cx.notify();
        }
    }

    fn note_unchanged(&self, path: &str, cx: &gpui::App) -> bool {
        let Some(shown) = &self.shown_note else {
            return false;
        };
        if shown.path != path {
            return false;
        }
        let Some(note) = self.notes.iter().find(|note| note.path == path) else {
            return false;
        };
        shown == note && self.shown_stamp == self.current_stamp(path, cx)
    }

    pub(super) fn current_stamp(
        &self,
        path: &str,
        cx: &gpui::App,
    ) -> Option<(Option<std::time::SystemTime>, u64)> {
        self.service.read(cx).note_stamp(path)
    }

    fn confirm_kept_note(&mut self, path: String, cx: &mut Context<Self>) {
        let task = self
            .service
            .update(cx, |service, cx| service.read_note(path.clone(), cx));
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.selected.as_deref() != Some(path.as_str()) {
                    return;
                }
                if result.is_err() {
                    this.panel_open = false;
                    this.selected = None;
                    this.prepared.clear();
                    this.show_preview(None, Vec::new());
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn draft_held(&self, path: &str) -> bool {
        self.drafts
            .get(path)
            .is_some_and(|draft| draft.conflict || draft.text != draft.disk)
    }
}
