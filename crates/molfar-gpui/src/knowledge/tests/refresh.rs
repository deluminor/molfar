use super::*;
use gpui::{ListOffset, ScrollStrategy, VisualTestContext, px};
use std::time::Duration;

fn scans(window: WindowHandle<Knowledge>, cx: &mut TestAppContext) -> u64 {
    window
        .update(cx, |view, _, cx| view.service.read(cx).scans_started())
        .unwrap()
}

fn show(window: WindowHandle<Knowledge>, cx: &mut TestAppContext) -> u64 {
    let before = scans(window, cx);
    window
        .update(cx, |view, _, cx| view.set_visible(true, cx))
        .unwrap();
    cx.run_until_parked();
    let after = scans(window, cx);
    assert_eq!(after, before + 1, "showing the page scans once");
    after
}

#[gpui::test]
fn a_visible_page_rescans_every_30_seconds_and_a_hidden_page_does_not(cx: &mut TestAppContext) {
    let vault = fixture(&[("beta.md", "Beta body\n")]);
    let window = open(cx, vault.data.clone());
    let started = show(window, cx);
    cx.executor().advance_clock(Duration::from_secs(30));
    cx.run_until_parked();
    assert_eq!(scans(window, cx), started + 1);
    cx.executor().advance_clock(Duration::from_secs(30));
    cx.run_until_parked();
    assert_eq!(scans(window, cx), started + 2);

    window
        .update(cx, |view, _, cx| view.set_visible(false, cx))
        .unwrap();
    let hidden = scans(window, cx);
    cx.executor().advance_clock(Duration::from_secs(90));
    cx.run_until_parked();
    assert_eq!(scans(window, cx), hidden);
}

#[gpui::test]
fn a_tick_waits_out_a_scan_a_save_and_a_send(cx: &mut TestAppContext) {
    let vault = fixture(&[("beta.md", "Beta body\n")]);
    let window = open(cx, vault.data.clone());
    let started = show(window, cx);
    window
        .update(cx, |view, _, _| {
            view.busy = true;
        })
        .unwrap();
    cx.executor().advance_clock(Duration::from_secs(30));
    cx.run_until_parked();
    assert_eq!(scans(window, cx), started);
    window
        .update(cx, |view, _, _| {
            view.busy = false;
            view.saving = true;
        })
        .unwrap();
    cx.executor().advance_clock(Duration::from_secs(30));
    cx.run_until_parked();
    assert_eq!(scans(window, cx), started);
    window
        .update(cx, |view, _, _| {
            view.saving = false;
            view.sending = true;
        })
        .unwrap();
    cx.executor().advance_clock(Duration::from_secs(30));
    cx.run_until_parked();
    assert_eq!(scans(window, cx), started);
    window
        .update(cx, |view, _, cx| {
            view.sending = false;
            view.auto_refresh(cx);
        })
        .unwrap();
    cx.run_until_parked();
    assert_eq!(scans(window, cx), started + 1);
}

#[gpui::test]
fn refresh_keeps_a_dirty_note_its_cursor_and_the_scroll_positions(cx: &mut TestAppContext) {
    let mut files = Vec::new();
    for index in 0..40 {
        files.push((format!("pack/n{index:02}.md"), "Body\n".to_string()));
    }
    files.push(("beta.md".into(), "Beta body\n".into()));
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, body)| (path.as_str(), body.as_str()))
        .collect();
    let vault = fixture(&refs);
    let window = open(cx, vault.data.clone());
    let visual = &mut VisualTestContext::from_window(window.into(), cx);
    window
        .update(visual, |view, _, cx| view.open_note("beta.md".into(), cx))
        .unwrap();
    visual.run_until_parked();
    window
        .update(visual, |view, _, cx| {
            view.preview = false;
            view.source.update(cx, |input, cx| {
                input.set_text("Beta body\n".into(), cx);
                input.place_cursor(1, cx);
            });
            view.note_list.scroll_to(ListOffset {
                item_ix: 1,
                offset_in_item: px(8.),
            });
            view.tree_scroll
                .scroll_to_item_strict(12, ScrollStrategy::Top);
            cx.notify();
        })
        .unwrap();
    visual.run_until_parked();
    let (cursor, expanded, preview) = window
        .update(visual, |view, _, cx| {
            (
                view.source.read(cx).cursor_offset(),
                view.expanded.clone(),
                view.note_list.logical_scroll_top(),
            )
        })
        .unwrap();
    assert_eq!(cursor, 1);
    assert!(!expanded.is_empty());
    // Uniform lists report a top index of 0 after layout. The scrolled-off row is the check.
    assert!(visual.debug_bounds("knowledge-note-0").is_none());
    show(window, visual);
    assert!(visual.debug_bounds("knowledge-note-0").is_none());
    window
        .update(visual, |view, _, cx| {
            assert_eq!(view.source.read(cx).content.as_ref(), "Beta body\n");
            assert_eq!(view.source.read(cx).cursor_offset(), 1);
            assert_eq!(view.selected.as_deref(), Some("beta.md"));
            assert!(view.panel_open);
            assert_eq!(view.expanded, expanded);
            assert_eq!(view.note_list.logical_scroll_top().item_ix, preview.item_ix);
            assert_eq!(
                view.note_list.logical_scroll_top().offset_in_item,
                preview.offset_in_item
            );
            view.source
                .update(cx, |input, cx| input.set_text("Unsaved edit\n".into(), cx));
        })
        .unwrap();
    std::fs::remove_file(vault.root.join("beta.md")).unwrap();
    cx.executor().advance_clock(Duration::from_secs(30));
    visual.run_until_parked();
    window
        .update(visual, |view, _, cx| {
            assert_eq!(view.source.read(cx).content.as_ref(), "Unsaved edit\n");
            assert_eq!(view.selected.as_deref(), Some("beta.md"));
            assert!(view.panel_open);
            assert_eq!(view.expanded, expanded);
        })
        .unwrap();
}

#[gpui::test]
fn a_clean_note_picks_up_an_external_edit(cx: &mut TestAppContext) {
    let vault = fixture(&[("beta.md", "Beta body\n")]);
    let window = open(cx, vault.data.clone());
    std::fs::write(vault.root.join("beta.md"), "Fresh from disk\n").unwrap();
    show(window, cx);
    window
        .update(cx, |view, _, cx| {
            assert_eq!(view.source.read(cx).content.as_ref(), "Fresh from disk\n");
            assert!(!view.drafts["beta.md"].conflict);
        })
        .unwrap();
}

#[gpui::test]
fn a_manual_rescan_keeps_the_cursor_when_the_text_is_unchanged(cx: &mut TestAppContext) {
    let vault = fixture(&[("beta.md", "Beta body\n")]);
    let window = open(cx, vault.data.clone());
    window
        .update(cx, |view, _, cx| {
            view.source
                .update(cx, |input, cx| input.place_cursor(2, cx));
            view.reload(cx);
        })
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |view, _, cx| {
            assert_eq!(view.source.read(cx).content.as_ref(), "Beta body\n");
            assert_eq!(view.source.read(cx).cursor_offset(), 2);
        })
        .unwrap();
}
