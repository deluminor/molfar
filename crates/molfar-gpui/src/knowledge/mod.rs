use crate::{
    host_pane::HostPane,
    input::{self, Input},
    theme::*,
};
use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyBinding, Subscription,
    UniformListScrollHandle, Window, div, prelude::*,
};
use molfar_core::knowledge::{ConnectionState, NoteProperty, VaultNote};
use std::collections::{HashMap, HashSet};

mod chrome;
mod connect;
mod context;
pub(crate) mod document;
mod drafts;
mod edit;
mod graph;
mod loading;
mod page;
mod panes;
mod refresh;
mod service;
mod service_companion;
mod service_external;
mod slide;
mod sync;
mod tasks;
#[cfg(test)]
mod tests;
mod tree;
mod types;

pub(crate) use document::{
    PreviewBlock, PreviewHost, PreviewItems, banner, parse_preview, render_preview,
};
use drafts::Draft;
use graph::GraphView;
pub(crate) use loading::{orbit_loader, skeleton_rows};
pub(crate) use service::{Event as VaultEvent, VaultService};
use tree::TreeRow;
use types::{GraphStats, ScanMeta};

pub(crate) enum Event {
    Close,
    /// Captures the chat destination before the note is read.
    BeginSend,
    AddToChat(molfar_core::knowledge::KnowledgeContext),
    /// The note panel or the page closed before delivery finished.
    CancelSend,
}

#[derive(Clone, Debug, PartialEq, gpui::Action)]
#[action(namespace = knowledge, no_json)]
pub(crate) struct OpenVaultNote(pub String);

/// Shows every note carrying a tag clicked in the preview.
#[derive(Clone, Debug, PartialEq, gpui::Action)]
#[action(namespace = knowledge, no_json)]
pub(crate) struct SearchVaultTag(pub String);

/// Link scheme for inline `#tags` in the preview.
pub(crate) const TAG_SCHEME: &str = "molfar-tag:";

gpui::actions!(knowledge, [SaveNote, ReloadNote, AddNoteToChat]);

pub(crate) fn bind(cx: &mut App) {
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    cx.bind_keys([
        KeyBinding::new(&format!("{modifier}-s"), SaveNote, Some("Knowledge")),
        KeyBinding::new(
            &format!("{modifier}-shift-enter"),
            AddNoteToChat,
            Some("Knowledge"),
        ),
    ]);
}

pub(crate) struct Knowledge {
    service: Entity<VaultService>,
    focus: FocusHandle,
    filter: Entity<Input>,
    source: Entity<Input>,
    loaded: bool,
    connecting: bool,
    state: ConnectionState,
    notes: Vec<VaultNote>,
    entries: Vec<molfar_core::knowledge::VaultEntry>,
    meta: ScanMeta,
    stats: GraphStats,
    graph: Entity<GraphView>,
    tree_pane: Entity<HostPane<Self>>,
    note_pane: Entity<HostPane<Self>>,
    tree_rows: Vec<(TreeRow, Option<usize>)>,
    expanded: HashSet<String>,
    callouts_toggled: HashSet<usize>,
    relations_open: bool,
    tree_open: bool,
    tree_slide: slide::Reveal,
    panel_slide: slide::Reveal,
    panel_open: bool,
    widths: panes::PaneWidths,
    resize: Option<panes::Resize>,
    neighbors_only: bool,
    selected: Option<String>,
    selection_generation: u64,
    send_epoch: u64,
    preview: bool,
    drafts: HashMap<String, Draft>,
    prepared: String,
    note: document::PreviewItems,
    note_list: gpui::ListState,
    note_path: Option<String>,
    relations: document::Relations,
    properties: Vec<NoteProperty>,
    applying: bool,
    busy: bool,
    saving: bool,
    saves_outstanding: u32,
    shown_note: Option<VaultNote>,
    shown_stamp: Option<(Option<std::time::SystemTime>, u64)>,
    sending: bool,
    context_error: Option<String>,
    visible: bool,
    _refresh: Option<gpui::Task<()>>,
    tree_scroll: UniformListScrollHandle,
    error: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Event> for Knowledge {}

impl Focusable for Knowledge {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Knowledge {
    pub(crate) fn new(service: Entity<VaultService>, cx: &mut Context<Self>) -> Self {
        let filter = cx.new(|cx| {
            Input::field(
                "Search vault",
                "Find notes, tags, aliases…",
                content(0.4),
                cx,
            )
        });
        let graph = cx.new(|_| GraphView::new());
        filter.update(cx, |input, _| input.set_font_size(12.));
        let source = cx.new(|cx| {
            let mut input = Input::editor(cx);
            input.set_font_size(13.);
            input.set_editor_path("note.md".into());
            input
        });
        let subscriptions = vec![
            Self::subscribe_graph(&graph, cx),
            cx.subscribe(&filter, |this, _, _: &input::Changed, cx| {
                this.rebuild_tree(cx);
                this.refresh_graph(cx);
                cx.notify();
            }),
            cx.subscribe(&source, |this, _, _: &input::Changed, cx| {
                if !this.applying {
                    this.remember_edit(cx);
                }
            }),
            cx.subscribe(&service, |this, service, _: &service::Event, cx| {
                let failed = service.read(cx).error().is_some();
                let before = this.vault_id();
                this.sync(cx);
                if this.connecting {
                    cx.notify();
                } else if matches!(this.state, ConnectionState::Ready(_)) {
                    if before.is_some() && before != this.vault_id() {
                        this.clear_vault(cx);
                    }
                    if !failed {
                        this.error = None;
                    }
                    if (this.visible || this.notes.is_empty())
                        && this.saves_outstanding <= 1
                        && !this.sending
                        && !this.applying
                    {
                        this.reload(cx);
                    } else {
                        cx.notify();
                    }
                } else if !failed {
                    this.clear_vault(cx);
                } else {
                    cx.notify();
                }
            }),
        ];
        let (tree_pane, note_pane) = Self::panes(cx);
        let mut this = Self {
            service,
            focus: cx.focus_handle(),
            filter,
            source,
            loaded: false,
            connecting: false,
            state: ConnectionState::Empty,
            notes: Vec::new(),
            entries: Vec::new(),
            meta: ScanMeta::default(),
            stats: GraphStats::default(),
            graph,
            tree_pane,
            note_pane,
            tree_rows: Vec::new(),
            expanded: HashSet::new(),
            callouts_toggled: HashSet::new(),
            relations_open: false,
            tree_open: true,
            tree_slide: slide::Reveal::new(true),
            panel_slide: slide::Reveal::new(false),
            panel_open: false,
            widths: panes::PaneWidths::default(),
            resize: None,
            neighbors_only: false,
            selected: None,
            selection_generation: 0,
            send_epoch: 0,
            preview: true,
            drafts: HashMap::new(),
            prepared: String::new(),
            note: document::PreviewItems::default(),
            note_list: gpui::ListState::new(0, gpui::ListAlignment::Top, gpui::px(600.)),
            note_path: None,
            relations: document::Relations::default(),
            properties: Vec::new(),
            applying: false,
            busy: false,
            saving: false,
            saves_outstanding: 0,
            shown_note: None,
            shown_stamp: None,
            sending: false,
            context_error: None,
            visible: false,
            _refresh: None,
            tree_scroll: UniformListScrollHandle::new(),
            error: None,
            _subscriptions: subscriptions,
        };
        this.sync(cx);
        this.restore_widths(cx);
        if matches!(this.state, ConnectionState::Ready(_)) {
            this.reload(cx);
        }
        this
    }
}

impl gpui::Render for Knowledge {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("knowledge")
            .debug_selector(|| "knowledge".into())
            .key_context("Knowledge")
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .bg(background_base())
            .capture_key_down(cx.listener(|_, event: &gpui::KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    cx.emit(Event::Close);
                    cx.stop_propagation();
                }
            }))
            .on_mouse_move(
                cx.listener(|this, event: &gpui::MouseMoveEvent, window, cx| {
                    this.drag_resize(event, window, cx);
                }),
            )
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, _, _, cx| this.end_resize(cx)),
            )
            .on_mouse_up_out(
                gpui::MouseButton::Left,
                cx.listener(|this, _, _, cx| this.end_resize(cx)),
            )
            .on_action(cx.listener(|this, _: &SaveNote, _, cx| this.save(cx)))
            .on_action(cx.listener(|this, _: &ReloadNote, _, cx| this.reload_note(cx)))
            .on_action(cx.listener(|this, _: &AddNoteToChat, _, cx| this.add_to_chat(cx)))
            .on_action(cx.listener(|this, action: &SearchVaultTag, _, cx| {
                this.search_tag(&action.0, cx);
            }))
            .on_action(cx.listener(|this, action: &OpenVaultNote, _, cx| {
                this.open_note(action.0.clone(), cx);
            }))
            .child(if !self.loaded {
                self.loading_screen("Opening Knowledge…", None)
            } else if self.connecting {
                self.loading_screen(
                    "Connecting to your vault…",
                    Some("Checking the folder before the first scan".into()),
                )
            } else if matches!(self.state, ConnectionState::Ready(_)) {
                self.workspace(window, cx)
            } else {
                let reason = match &self.state {
                    ConnectionState::Broken(reason) => Some(reason.clone()),
                    _ => self.error.clone(),
                };
                self.hero(reason, cx)
            })
    }
}
