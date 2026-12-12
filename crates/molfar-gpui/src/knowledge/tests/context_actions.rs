use super::context::{sent, watch};
use super::*;
use gpui::VisualTestContext;

fn shortcut() -> &'static str {
    if cfg!(target_os = "macos") {
        "cmd-shift-enter"
    } else {
        "ctrl-shift-enter"
    }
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
    visual.simulate_keystrokes(shortcut());
    visual.run_until_parked();
    assert_eq!(sent(&seen), 1);
}

#[gpui::test]
fn a_closed_panel_and_a_save_in_progress_do_not_send(cx: &mut TestAppContext) {
    cx.update(super::super::bind);
    let vault = fixture(&[("beta.md", "Beta body\n")]);
    let window = open(cx, vault.data.clone());
    let visual = &mut VisualTestContext::from_window(window.into(), cx);
    let (_keep, seen) = watch(window, visual);
    window
        .update(visual, |view, window, cx| {
            window.focus(&view.focus_handle(cx), cx);
            view.panel_open = false;
        })
        .unwrap();
    visual.simulate_keystrokes(shortcut());
    visual.run_until_parked();
    window
        .update(visual, |view, window, cx| {
            view.panel_open = true;
            view.saving = true;
            window.focus(&view.focus_handle(cx), cx);
        })
        .unwrap();
    visual.simulate_keystrokes(shortcut());
    visual.run_until_parked();
    assert_eq!(sent(&seen), 0);
    window
        .update(visual, |view, _, _| assert!(!view.sending))
        .unwrap();
}

#[gpui::test]
fn switching_away_and_back_during_the_read_drops_the_send(cx: &mut TestAppContext) {
    let vault = fixture(&[("beta.md", "Beta body\n"), ("notes/alpha.md", "Alpha\n")]);
    let window = open(cx, vault.data.clone());
    let (_keep, seen) = watch(window, cx);
    window
        .update(cx, |view, _, cx| {
            view.add_to_chat(cx);
            view.open_note("notes/alpha.md".into(), cx);
            view.open_note("beta.md".into(), cx);
        })
        .unwrap();
    cx.run_until_parked();
    assert_eq!(sent(&seen), 0);
}
