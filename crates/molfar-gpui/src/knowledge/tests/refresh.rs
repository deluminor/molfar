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

#[gpui::test]
fn an_incomplete_scan_keeps_a_note_the_scan_did_not_visit(cx: &mut TestAppContext) {
    let vault = fixture(&[("beta.md", "Beta body\n")]);
    let window = open(cx, vault.data.clone());
    window
        .update(cx, |view, _, cx| view.set_visible(true, cx))
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |view, _, cx| {
            let ConnectionState::Ready(connection) = view.state.clone() else {
                panic!("vault ready");
            };
            view.apply_snapshot(
                molfar_core::knowledge::VaultSnapshot {
                    connection,
                    entries: Vec::new(),
                    notes: Vec::new(),
                    warnings: Vec::new(),
                    truncated: true,
                },
                true,
                cx,
            );
        })
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |view, _, _| {
            assert_eq!(view.selected.as_deref(), Some("beta.md"));
        })
        .unwrap();
    std::fs::remove_file(vault.root.join("beta.md")).unwrap();
    window
        .update(cx, |view, _, cx| {
            let ConnectionState::Ready(connection) = view.state.clone() else {
                panic!("vault ready");
            };
            view.apply_snapshot(
                molfar_core::knowledge::VaultSnapshot {
                    connection,
                    entries: Vec::new(),
                    notes: Vec::new(),
                    warnings: Vec::new(),
                    truncated: false,
                },
                true,
                cx,
            );
        })
        .unwrap();
    window
        .update(cx, |view, _, _| assert!(view.selected.is_none()))
        .unwrap();
}

#[gpui::test]
fn an_unchanged_note_is_not_reread_on_later_ticks(cx: &mut TestAppContext) {
    let vault = fixture(&[("beta.md", "Beta body\n")]);
    let window = open(cx, vault.data.clone());
    show(window, cx);
    let reads = window
        .update(cx, |view, _, cx| view.service.read(cx).reads_started())
        .unwrap();
    cx.executor().advance_clock(Duration::from_secs(60));
    cx.run_until_parked();
    assert_eq!(
        window
            .update(cx, |view, _, cx| view.service.read(cx).reads_started())
            .unwrap(),
        reads
    );
    std::fs::write(vault.root.join("beta.md"), "Beta body changed\n").unwrap();
    cx.executor().advance_clock(Duration::from_secs(30));
    cx.run_until_parked();
    assert!(
        window
            .update(cx, |view, _, cx| view.service.read(cx).reads_started())
            .unwrap()
            > reads
    );
}

#[gpui::test]
fn overlapping_saves_keep_the_timer_paused_until_the_last_one_finishes(cx: &mut TestAppContext) {
    let vault = fixture(&[("beta.md", "Beta body\n")]);
    let window = open(cx, vault.data.clone());
    let started = show(window, cx);
    let release = window
        .update(cx, |view, _, cx| {
            view.service.update(cx, |service, _| service.hold_saves())
        })
        .unwrap();
    window
        .update(cx, |view, _, cx| {
            view.save(cx);
            view.save(cx);
        })
        .unwrap();
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(30));
    cx.run_until_parked();
    assert_eq!(scans(window, cx), started);
    release.try_send(()).unwrap();
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(30));
    cx.run_until_parked();
    assert_eq!(scans(window, cx), started);
    release.try_send(()).unwrap();
    cx.run_until_parked();
    assert_eq!(scans(window, cx), started + 1);
}

#[gpui::test]
fn a_hidden_page_ignores_a_vault_change_until_it_is_shown(cx: &mut TestAppContext) {
    let vault = fixture(&[("beta.md", "Beta body\n")]);
    let window = open(cx, vault.data.clone());
    show(window, cx);
    window
        .update(cx, |view, _, cx| view.set_visible(false, cx))
        .unwrap();
    let hidden = scans(window, cx);
    window.update(cx, |view, _, cx| view.save(cx)).unwrap();
    cx.run_until_parked();
    assert_eq!(scans(window, cx), hidden);
    window
        .update(cx, |view, _, cx| view.set_visible(true, cx))
        .unwrap();
    cx.run_until_parked();
    assert_eq!(scans(window, cx), hidden + 1);
}
