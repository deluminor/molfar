use super::*;
use gpui::px;
use std::time::Duration;

#[gpui::test]
fn a_filtered_note_keeps_its_selection_and_a_closed_panel(cx: &mut TestAppContext) {
    let vault = fixture(&[("beta.md", "Beta body\n")]);
    let window = open(cx, vault.data.clone());
    window
        .update(cx, |view, _, cx| view.set_visible(true, cx))
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |view, _, cx| {
            view.panel_open = false;
            view.filter
                .update(cx, |input, cx| input.set_text("zzz-absent".into(), cx));
        })
        .unwrap();
    cx.executor().advance_clock(Duration::from_secs(30));
    cx.run_until_parked();
    window
        .update(cx, |view, _, _| {
            assert_eq!(view.selected.as_deref(), Some("beta.md"));
            assert!(!view.panel_open);
        })
        .unwrap();
}

#[gpui::test]
fn a_filtered_dirty_note_does_not_reopen_a_closed_panel(cx: &mut TestAppContext) {
    let vault = fixture(&[("beta.md", "Beta body\n")]);
    let window = open(cx, vault.data.clone());
    window
        .update(cx, |view, _, cx| view.set_visible(true, cx))
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |view, _, cx| {
            view.source
                .update(cx, |input, cx| input.set_text("Unsaved edit\n".into(), cx));
            view.panel_open = false;
            view.filter
                .update(cx, |input, cx| input.set_text("zzz-absent".into(), cx));
        })
        .unwrap();
    cx.executor().advance_clock(Duration::from_secs(30));
    cx.run_until_parked();
    window
        .update(cx, |view, _, cx| {
            assert_eq!(view.selected.as_deref(), Some("beta.md"));
            assert!(!view.panel_open);
            assert_eq!(view.source.read(cx).content.as_ref(), "Unsaved edit\n");
        })
        .unwrap();
}

#[gpui::test]
fn a_clean_external_edit_keeps_the_cursor_and_the_scroll_position(cx: &mut TestAppContext) {
    let vault = fixture(&[("beta.md", "Beta body\n")]);
    let window = open(cx, vault.data.clone());
    window
        .update(cx, |view, _, cx| view.set_visible(true, cx))
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |view, _, cx| {
            view.source.update(cx, |input, cx| {
                input.place_cursor(1, cx);
                input.set_scroll_offset(px(24.));
            });
        })
        .unwrap();
    std::fs::write(vault.root.join("beta.md"), "Fresh from disk\n").unwrap();
    cx.executor().advance_clock(Duration::from_secs(30));
    cx.run_until_parked();
    window
        .update(cx, |view, _, cx| {
            let source = view.source.read(cx);
            assert_eq!(source.content.as_ref(), "Fresh from disk\n");
            assert_eq!(source.cursor_offset(), 1);
            assert_eq!(source.scroll_offset(), px(24.));
        })
        .unwrap();
}
