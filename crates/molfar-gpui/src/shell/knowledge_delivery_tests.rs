use super::knowledge_chat_tests::{connect, open_note, scans, send, vault};
use super::*;
use std::time::Duration;

#[gpui::test]
fn the_outgoing_prompt_names_the_file_and_omits_the_note_body(cx: &mut gpui::TestAppContext) {
    let (window, _, _) = super::tests::window(cx);
    let (_dir, root) = vault("Note body\n");
    connect(window, &root, cx);
    let mut visual = open_note(window, cx);
    send(window, &mut visual);
    let (draft, path, project) = window
        .update(&mut visual, |shell, _, cx| {
            let id = shell.workspace.active.unwrap();
            let view = shell.sessions[&id].read(cx);
            (
                view.input.read(cx).content.to_string(),
                view.attachment_paths()[0].clone(),
                shell.workspace.project.clone(),
            )
        })
        .unwrap();
    let prompt =
        molfar_core::composer::prepare_prompt(&draft, &project, std::slice::from_ref(&path))
            .unwrap();
    assert!(!prompt.contains("<attached_file>"));
    assert!(!prompt.contains("Note body"));
    assert!(prompt.contains("read it from disk or the attachment"));
    std::fs::write(&path, "Changed body\n").unwrap();
    let error = molfar_core::composer::prepare_prompt(&draft, &project, &[path]).unwrap_err();
    assert_eq!(
        error,
        "This note changed on disk. Add it to the chat again before sending."
    );
}

#[gpui::test]
fn navigation_during_the_read_leaves_the_composer_unchanged(cx: &mut gpui::TestAppContext) {
    let (window, _, _) = super::tests::window(cx);
    let (_dir, root) = vault("Note body\n");
    connect(window, &root, cx);
    let mut visual = open_note(window, cx);
    let before = window
        .update(&mut visual, |shell, _, cx| {
            let id = shell.workspace.active.unwrap();
            let view = shell.sessions[&id].read(cx);
            (id, view.input.read(cx).content.to_string())
        })
        .unwrap();
    window
        .update(&mut visual, |shell, window, cx| {
            let knowledge = shell.knowledge.clone().expect("knowledge");
            window.focus(&knowledge.focus_handle(cx), cx);
            window.dispatch_action(Box::new(crate::knowledge::AddNoteToChat), cx);
        })
        .unwrap();
    window
        .update(&mut visual, |shell, _, _| shell.navigation_revision += 1)
        .unwrap();
    visual.run_until_parked();
    window
        .update(&mut visual, |shell, _, cx| {
            assert_eq!(shell.active_app_view, Some(app_views::AppView::Knowledge));
            let view = shell.sessions[&before.0].read(cx);
            assert_eq!(view.input.read(cx).content.as_ref(), before.1);
            assert!(view.attachment_paths().is_empty());
            let knowledge = shell.knowledge.as_ref().unwrap().read(cx);
            assert!(!knowledge.is_sending());
        })
        .unwrap();
}

#[gpui::test]
fn a_second_trigger_does_not_queue_another_session(cx: &mut gpui::TestAppContext) {
    let (window, _, _) = super::tests::window(cx);
    let (_dir, root) = vault("Note body\n");
    connect(window, &root, cx);
    let mut visual = open_note(window, cx);
    let before = window
        .update(&mut visual, |shell, _, _| {
            shell.workspace.active = None;
            shell.sessions.len()
        })
        .unwrap();
    window
        .update(&mut visual, |shell, window, cx| {
            let knowledge = shell.knowledge.clone().expect("knowledge");
            window.focus(&knowledge.focus_handle(cx), cx);
            window.dispatch_action(Box::new(crate::knowledge::AddNoteToChat), cx);
            window.dispatch_action(Box::new(crate::knowledge::AddNoteToChat), cx);
        })
        .unwrap();
    visual.run_until_parked();
    window
        .update(&mut visual, |shell, _, _| {
            assert_eq!(shell.sessions.len(), before + 1);
        })
        .unwrap();
}

#[gpui::test]
fn a_second_trigger_during_session_creation_does_not_queue_another(cx: &mut gpui::TestAppContext) {
    let (window, _, _) = super::tests::window(cx);
    let (_dir, root) = vault("Note body\n");
    connect(window, &root, cx);
    let mut visual = open_note(window, cx);
    let before = window
        .update(&mut visual, |shell, _, _| {
            shell.workspace.active = None;
            shell.sessions.len()
        })
        .unwrap();
    let release = window
        .update(&mut visual, |shell, _, _| shell.hold_session_creates())
        .unwrap();
    window
        .update(&mut visual, |shell, window, cx| {
            let knowledge = shell.knowledge.clone().expect("knowledge");
            window.focus(&knowledge.focus_handle(cx), cx);
            window.dispatch_action(Box::new(crate::knowledge::AddNoteToChat), cx);
        })
        .unwrap();
    visual.run_until_parked();
    window
        .update(&mut visual, |shell, window, cx| {
            let knowledge = shell.knowledge.clone().expect("knowledge");
            window.focus(&knowledge.focus_handle(cx), cx);
            window.dispatch_action(Box::new(crate::knowledge::AddNoteToChat), cx);
        })
        .unwrap();
    release.try_send(()).unwrap();
    visual.run_until_parked();
    window
        .update(&mut visual, |shell, _, _| {
            assert_eq!(shell.sessions.len(), before + 1);
        })
        .unwrap();
}

#[gpui::test]
fn leaving_during_session_creation_keeps_the_note_off_the_current_focus(
    cx: &mut gpui::TestAppContext,
) {
    let (window, _, _) = super::tests::window(cx);
    let (_dir, root) = vault("Note body\n");
    connect(window, &root, cx);
    let mut visual = open_note(window, cx);
    let (captured, known) = window
        .update(&mut visual, |shell, _, _| {
            shell.workspace.active = None;
            (
                shell.workspace.project.clone(),
                shell.sessions.keys().copied().collect::<Vec<_>>(),
            )
        })
        .unwrap();
    let release = window
        .update(&mut visual, |shell, _, _| shell.hold_session_creates())
        .unwrap();
    window
        .update(&mut visual, |shell, window, cx| {
            let knowledge = shell.knowledge.clone().expect("knowledge");
            window.focus(&knowledge.focus_handle(cx), cx);
            window.dispatch_action(Box::new(crate::knowledge::AddNoteToChat), cx);
        })
        .unwrap();
    visual.run_until_parked();
    window
        .update(&mut visual, |shell, _, _| {
            shell.workspace.project = format!("{captured}-other");
        })
        .unwrap();
    release.try_send(()).unwrap();
    visual.run_until_parked();
    window
        .update(&mut visual, |shell, _, cx| {
            assert!(shell.workspace.active.is_none());
            assert_eq!(shell.workspace.project, format!("{captured}-other"));
            let id = shell
                .sessions
                .keys()
                .copied()
                .find(|id| !known.contains(id))
                .expect("created session");
            let view = shell.sessions[&id].read(cx);
            assert_eq!(view.summary.cwd, captured);
            assert!(view.input.read(cx).content.contains("Knowledge source:"));
            assert_eq!(view.attachment_paths().len(), 1);
        })
        .unwrap();
}

#[gpui::test]
fn a_terminal_pane_does_not_block_a_new_knowledge_session(cx: &mut gpui::TestAppContext) {
    let (window, _, _) = super::tests::window(cx);
    let (_dir, root) = vault("Note body\n");
    connect(window, &root, cx);
    let mut visual = open_note(window, cx);
    let before = window
        .update(&mut visual, |shell, _, _| {
            shell.workspace.active = Some(9_001);
            shell.sessions.len()
        })
        .unwrap();
    send(window, &mut visual);
    window
        .update(&mut visual, |shell, _, _| {
            assert_eq!(shell.sessions.len(), before + 1);
            assert!(shell.error.is_none());
        })
        .unwrap();
}

#[gpui::test]
fn closing_the_page_during_the_read_drops_the_delivery(cx: &mut gpui::TestAppContext) {
    let (window, _, _) = super::tests::window(cx);
    let (_dir, root) = vault("Note body\n");
    connect(window, &root, cx);
    let mut visual = open_note(window, cx);
    let before = window
        .update(&mut visual, |shell, _, cx| {
            let id = shell.workspace.active.unwrap();
            let text = shell.sessions[&id]
                .read(cx)
                .input
                .read(cx)
                .content
                .to_string();
            (id, text, shell.sessions.len())
        })
        .unwrap();
    let release = window
        .update(&mut visual, |shell, _, cx| {
            shell
                .knowledge
                .as_ref()
                .unwrap()
                .update(cx, |knowledge, cx| knowledge.hold_reads(cx))
        })
        .unwrap();
    window
        .update(&mut visual, |shell, window, cx| {
            let knowledge = shell.knowledge.clone().expect("knowledge");
            window.focus(&knowledge.focus_handle(cx), cx);
            window.dispatch_action(Box::new(crate::knowledge::AddNoteToChat), cx);
        })
        .unwrap();
    visual.run_until_parked();
    window
        .update(&mut visual, |shell, _, cx| {
            shell
                .knowledge
                .as_ref()
                .unwrap()
                .update(cx, |knowledge, cx| knowledge.set_visible(false, cx));
        })
        .unwrap();
    release.try_send(()).unwrap();
    visual.run_until_parked();
    window
        .update(&mut visual, |shell, _, cx| {
            assert_eq!(shell.sessions.len(), before.2);
            let view = shell.sessions[&before.0].read(cx);
            assert_eq!(view.input.read(cx).content.as_ref(), before.1);
            assert!(view.attachment_paths().is_empty());
        })
        .unwrap();
}

#[gpui::test]
fn readding_a_note_at_the_attachment_limit_updates_the_reference(cx: &mut gpui::TestAppContext) {
    let (window, _, _) = super::tests::window(cx);
    let (_dir, root) = vault("Note body\n");
    connect(window, &root, cx);
    let mut visual = open_note(window, cx);
    send(window, &mut visual);
    let extras: Vec<std::path::PathBuf> = (0..19)
        .map(|index| {
            let path = root.join(format!("extra-{index}.txt"));
            std::fs::write(&path, "x").unwrap();
            path
        })
        .collect();
    window
        .update(&mut visual, |shell, _, cx| {
            let id = shell.workspace.active.unwrap();
            shell.sessions[&id].update(cx, |view, cx| view.add_attachments(extras, cx));
        })
        .unwrap();
    visual.run_until_parked();
    std::fs::write(root.join("note.md"), "Fresh note\n").unwrap();
    visual = open_note(window, cx);
    send(window, &mut visual);
    window
        .update(&mut visual, |shell, _, cx| {
            assert!(shell.error.is_none());
            let id = shell.workspace.active.unwrap();
            let view = shell.sessions[&id].read(cx);
            assert_eq!(view.attachment_paths().len(), 20);
            assert_eq!(
                view.input
                    .read(cx)
                    .content
                    .matches("Knowledge source:")
                    .count(),
                1
            );
        })
        .unwrap();
}

#[gpui::test]
fn a_later_send_replaces_the_reference_revision(cx: &mut gpui::TestAppContext) {
    let (window, _, _) = super::tests::window(cx);
    let (_dir, root) = vault("Note body\n");
    connect(window, &root, cx);
    let mut visual = open_note(window, cx);
    send(window, &mut visual);
    let previous = window
        .update(&mut visual, |shell, _, cx| {
            let id = shell.workspace.active.unwrap();
            shell.sessions[&id]
                .read(cx)
                .input
                .read(cx)
                .content
                .to_string()
        })
        .unwrap();
    std::fs::write(root.join("note.md"), "Fresh note\n").unwrap();
    visual = open_note(window, cx);
    send(window, &mut visual);
    window
        .update(&mut visual, |shell, _, cx| {
            let id = shell.workspace.active.unwrap();
            let draft = shell.sessions[&id]
                .read(cx)
                .input
                .read(cx)
                .content
                .to_string();
            assert_eq!(draft.matches("Knowledge source:").count(), 1);
            assert_ne!(draft, previous);
            assert_eq!(shell.sessions[&id].read(cx).attachment_paths().len(), 1);
        })
        .unwrap();
}

#[gpui::test]
fn settings_hide_knowledge_scans_until_they_close(cx: &mut gpui::TestAppContext) {
    let (window, _, _) = super::tests::window(cx);
    let (_dir, root) = vault("Note body\n");
    connect(window, &root, cx);
    let mut visual = open_note(window, cx);
    let before = scans(window, &mut visual);
    window
        .update(&mut visual, |shell, window, cx| {
            shell.open_settings(crate::settings::Section::General, window, cx);
        })
        .unwrap();
    visual.executor().advance_clock(Duration::from_secs(30));
    visual.run_until_parked();
    assert_eq!(scans(window, &mut visual), before);
    window
        .update(&mut visual, |shell, _, cx| {
            shell.knowledge_window_activated(cx)
        })
        .unwrap();
    visual.run_until_parked();
    assert_eq!(scans(window, &mut visual), before);
    window
        .update(&mut visual, |shell, window, cx| {
            shell.close_settings(window, cx)
        })
        .unwrap();
    visual.run_until_parked();
    assert_eq!(scans(window, &mut visual), before + 1);
}
