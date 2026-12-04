use super::*;
use gpui::{Subscription, VisualTestContext};
use molfar_core::knowledge::MAX_KNOWLEDGE_CONTEXT_BYTES;
use std::sync::{Arc, Mutex};

fn watch(
    window: WindowHandle<Knowledge>,
    cx: &mut TestAppContext,
) -> (
    Subscription,
    Arc<Mutex<Vec<molfar_core::knowledge::KnowledgeContext>>>,
) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = seen.clone();
    let subscription = window
        .update(cx, |_, _, cx| {
            let entity = cx.entity();
            cx.subscribe(&entity, move |_, _, event, _| {
                if let Event::AddToChat(context) = event {
                    record.lock().expect("context events").push(context.clone());
                }
            })
        })
        .unwrap();
    (subscription, seen)
}

fn sent(seen: &Mutex<Vec<molfar_core::knowledge::KnowledgeContext>>) -> usize {
    seen.lock().expect("context events").len()
}

#[gpui::test]
fn a_saved_note_emits_one_context_with_the_vault_path_and_revision(cx: &mut TestAppContext) {
    let vault = fixture(&[("beta.md", "Beta body\n"), ("notes/alpha.md", "Alpha\n")]);
    let window = open(cx, vault.data.clone());
    let (_keep, seen) = watch(window, cx);
    let revision = window
        .update(cx, |view, _, _| view.drafts["beta.md"].revision.clone())
        .unwrap();
    window
        .update(cx, |view, _, cx| view.add_to_chat(cx))
        .unwrap();
    cx.run_until_parked();
    let events = seen.lock().expect("context events").clone();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].file_path, vault.root.join("beta.md"));
    assert_eq!(events[0].revision, revision);
    assert_eq!(events[0].path, "beta.md");
    assert_eq!(events[0].title, "beta");
}

#[gpui::test]
fn dirty_conflict_empty_and_oversized_notes_report_the_tauri_error(cx: &mut TestAppContext) {
    let oversized = "x".repeat(MAX_KNOWLEDGE_CONTEXT_BYTES + 1);
    let vault = fixture(&[
        ("beta.md", "Beta body\n"),
        ("blank.md", " \n"),
        ("big.md", oversized.as_str()),
    ]);
    let window = open(cx, vault.data.clone());
    let visual = &mut VisualTestContext::from_window(window.into(), cx);
    let (_keep, seen) = watch(window, visual);
    window
        .update(visual, |view, _, cx| {
            view.source
                .update(cx, |input, cx| input.set_text("Dirty\n".into(), cx));
        })
        .unwrap();
    visual.run_until_parked();
    let button = visual.debug_bounds("knowledge-add-to-chat").unwrap();
    visual.simulate_click(button.center(), Default::default());
    visual.run_until_parked();
    assert_eq!(sent(&seen), 0);
    window
        .update(visual, |view, _, _| assert!(view.context_error.is_none()))
        .unwrap();
    window
        .update(visual, |view, _, cx| view.add_to_chat(cx))
        .unwrap();
    visual.run_until_parked();
    window
        .update(visual, |view, _, _| {
            assert_eq!(
                view.context_error.as_deref(),
                Some("Save or resolve your draft before adding agent context.")
            );
        })
        .unwrap();
    assert_eq!(sent(&seen), 0);

    window
        .update(visual, |view, _, cx| {
            let disk = view.drafts["beta.md"].disk.clone();
            {
                let draft = view.drafts.get_mut("beta.md").unwrap();
                draft.text = disk.clone();
                draft.conflict = true;
            }
            view.source.update(cx, |input, cx| input.set_text(disk, cx));
            view.add_to_chat(cx);
        })
        .unwrap();
    visual.run_until_parked();
    window
        .update(visual, |view, _, _| {
            assert_eq!(
                view.context_error.as_deref(),
                Some("Save or resolve your draft before adding agent context.")
            );
        })
        .unwrap();
    assert_eq!(sent(&seen), 0);

    window
        .update(visual, |view, _, cx| view.open_note("blank.md".into(), cx))
        .unwrap();
    visual.run_until_parked();
    window
        .update(visual, |view, _, cx| {
            assert!(view.context_error.is_none());
            view.add_to_chat(cx);
        })
        .unwrap();
    visual.run_until_parked();
    assert!(visual.debug_bounds("knowledge-context-error").is_some());
    window
        .update(visual, |view, _, _| {
            assert_eq!(
                view.context_error.as_deref(),
                Some("This note is empty. Add content before sending it to an agent.")
            );
        })
        .unwrap();
    assert_eq!(sent(&seen), 0);

    window
        .update(visual, |view, _, cx| view.open_note("big.md".into(), cx))
        .unwrap();
    visual.run_until_parked();
    window
        .update(visual, |view, _, _| assert!(view.context_error.is_none()))
        .unwrap();
    window
        .update(visual, |view, _, cx| view.add_to_chat(cx))
        .unwrap();
    visual.run_until_parked();
    window
        .update(visual, |view, _, _| {
            assert_eq!(
                view.context_error.as_deref(),
                Some("This note exceeds the 128 KiB context limit. Choose a smaller note.")
            );
        })
        .unwrap();
    assert_eq!(sent(&seen), 0);

    window
        .update(visual, |view, _, cx| {
            view.selected = Some("missing.md".into());
            view.add_to_chat(cx);
        })
        .unwrap();
    window
        .update(visual, |view, _, _| {
            assert_eq!(
                view.context_error.as_deref(),
                Some("This note has no saved revision.")
            );
        })
        .unwrap();
    assert_eq!(sent(&seen), 0);
}

#[gpui::test]
fn an_edit_or_a_selection_change_during_the_read_sends_nothing(cx: &mut TestAppContext) {
    let vault = fixture(&[("beta.md", "Beta body\n"), ("notes/alpha.md", "Alpha\n")]);
    let window = open(cx, vault.data.clone());
    let (_keep, seen) = watch(window, cx);
    window
        .update(cx, |view, _, cx| {
            view.add_to_chat(cx);
            view.source
                .update(cx, |input, cx| input.set_text("Changed\n".into(), cx));
        })
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |view, _, _| {
            assert_eq!(
                view.context_error.as_deref(),
                Some("The selected draft changed while loading context. Try again.")
            );
        })
        .unwrap();
    assert_eq!(sent(&seen), 0);

    window
        .update(cx, |view, _, cx| {
            view.open_note("beta.md".into(), cx);
        })
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |view, _, cx| {
            let disk = view.drafts["beta.md"].disk.clone();
            view.drafts.get_mut("beta.md").unwrap().text = disk;
            view.context_error = None;
            view.add_to_chat(cx);
            view.open_note("notes/alpha.md".into(), cx);
        })
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |view, _, _| assert!(view.context_error.is_none()))
        .unwrap();
    assert_eq!(sent(&seen), 0);
}

#[gpui::test]
fn a_second_trigger_while_sending_is_ignored(cx: &mut TestAppContext) {
    let vault = fixture(&[("beta.md", "Beta body\n")]);
    let window = open(cx, vault.data.clone());
    let visual = &mut VisualTestContext::from_window(window.into(), cx);
    let (_keep, seen) = watch(window, visual);
    window
        .update(visual, |view, _, cx| {
            view.add_to_chat(cx);
            assert!(view.sending);
            view.add_to_chat(cx);
        })
        .unwrap();
    let button = visual.debug_bounds("knowledge-add-to-chat");
    if let Some(button) = button {
        visual.simulate_click(button.center(), Default::default());
    }
    visual.run_until_parked();
    assert_eq!(sent(&seen), 1);
    window
        .update(visual, |view, _, _| assert!(!view.sending))
        .unwrap();
}

#[gpui::test]
fn the_button_stays_disabled_while_saving(cx: &mut TestAppContext) {
    let vault = fixture(&[("beta.md", "Beta body\n")]);
    let window = open(cx, vault.data.clone());
    let visual = &mut VisualTestContext::from_window(window.into(), cx);
    let (_keep, seen) = watch(window, visual);
    window
        .update(visual, |view, _, cx| {
            view.source
                .update(cx, |input, cx| input.set_text("Saved later\n".into(), cx));
            view.save(cx);
            assert!(view.saving);
        })
        .unwrap();
    visual.run_until_parked();
    window
        .update(visual, |view, _, _| assert!(!view.saving))
        .unwrap();
    window
        .update(visual, |view, _, cx| {
            view.saving = true;
            cx.notify();
        })
        .unwrap();
    visual.run_until_parked();
    let button = visual.debug_bounds("knowledge-add-to-chat").unwrap();
    visual.simulate_click(button.center(), Default::default());
    visual.run_until_parked();
    assert_eq!(sent(&seen), 0);
    window
        .update(visual, |view, _, _| assert!(!view.sending))
        .unwrap();
}

#[gpui::test]
fn the_shortcut_sends_the_open_note(cx: &mut TestAppContext) {
    cx.update(super::super::bind);
    let vault = fixture(&[("beta.md", "Beta body\n")]);
    let window = open(cx, vault.data.clone());
    let visual = &mut VisualTestContext::from_window(window.into(), cx);
    let (_keep, seen) = watch(window, visual);
    window
        .update(visual, |view, window, cx| {
            window.focus(&view.focus_handle(cx), cx);
        })
        .unwrap();
    let key = if cfg!(target_os = "macos") {
        "cmd-shift-enter"
    } else {
        "ctrl-shift-enter"
    };
    visual.simulate_keystrokes(key);
    visual.run_until_parked();
    assert_eq!(sent(&seen), 1);
}
