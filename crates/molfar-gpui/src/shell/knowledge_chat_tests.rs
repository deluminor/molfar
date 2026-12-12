use super::*;
use gpui::VisualTestContext;
use std::time::Duration;

pub(super) fn vault(body: &str) -> (TempfileDir, std::path::PathBuf) {
    let root = std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("molfar-knowledge-chat-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("note.md"), body).unwrap();
    (TempfileDir(root.clone()), root)
}

pub(super) struct TempfileDir(std::path::PathBuf);

impl Drop for TempfileDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(super) fn connect(
    window: gpui::WindowHandle<Shell>,
    root: &std::path::Path,
    cx: &mut gpui::TestAppContext,
) {
    window
        .update(cx, |shell, _, cx| {
            let service = shell.ensure_vault(cx);
            service.update(cx, |service, cx| {
                service.connect(root.to_string_lossy().into_owned(), cx);
            });
        })
        .unwrap();
    cx.run_until_parked();
}

pub(super) fn open_note(
    window: gpui::WindowHandle<Shell>,
    cx: &mut gpui::TestAppContext,
) -> VisualTestContext {
    window
        .update(cx, |shell, window, cx| shell.open_knowledge(window, cx))
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |shell, _, cx| {
            shell
                .knowledge
                .as_ref()
                .unwrap()
                .update(cx, |knowledge, cx| {
                    knowledge.open_note("note.md".into(), cx)
                });
        })
        .unwrap();
    cx.run_until_parked();
    let visual = VisualTestContext::from_window(window.into(), cx);
    visual.simulate_resize(gpui::size(gpui::px(1600.), gpui::px(1000.)));
    visual.run_until_parked();
    visual
}

pub(super) fn send(window: gpui::WindowHandle<Shell>, visual: &mut VisualTestContext) {
    window
        .update(visual, |shell, window, cx| {
            let knowledge = shell.knowledge.clone().expect("knowledge");
            window.focus(&knowledge.focus_handle(cx), cx);
            window.dispatch_action(Box::new(crate::knowledge::AddNoteToChat), cx);
        })
        .unwrap();
    visual.run_until_parked();
}

pub(super) fn scans(window: gpui::WindowHandle<Shell>, cx: &mut gpui::TestAppContext) -> u64 {
    window
        .update(cx, |shell, _, cx| {
            shell.vault.as_ref().unwrap().read(cx).scans_started()
        })
        .unwrap()
}

#[gpui::test]
fn the_active_session_gains_one_chip_and_one_reference(cx: &mut gpui::TestAppContext) {
    let (window, _, _) = super::tests::window(cx);
    let (_dir, root) = vault("Note body\n");
    connect(window, &root, cx);
    let mut visual = open_note(window, cx);
    let before = window
        .update(&mut visual, |shell, _, cx| {
            let id = shell.workspace.active.unwrap();
            let view = shell.sessions[&id].read(cx);
            (
                id,
                view.input.read(cx).content.to_string(),
                view.attachment_paths().len(),
            )
        })
        .unwrap();
    send(window, &mut visual);
    window
        .update(&mut visual, |shell, _, cx| {
            assert!(shell.active_app_view.is_none());
            let view = shell.sessions[&before.0].read(cx);
            let draft = view.input.read(cx).content.to_string();
            assert_eq!(
                draft.matches("Knowledge note attached as a file").count(),
                1
            );
            assert!(draft.contains("Knowledge source:"));
            assert!(!draft.contains("Note body"));
            assert_eq!(view.attachment_paths().len(), 1);
            assert_eq!(view.attachment_paths()[0].file_name().unwrap(), "note.md");
        })
        .unwrap();
    assert!(visual.debug_bounds("composer-attachments").is_some());

    visual = open_note(window, cx);
    send(window, &mut visual);
    window
        .update(&mut visual, |shell, _, cx| {
            let view = shell.sessions[&before.0].read(cx);
            assert_eq!(view.input.read(cx).content.matches("File: ").count(), 1);
            assert_eq!(view.attachment_paths().len(), 1);
        })
        .unwrap();
}

#[gpui::test]
fn a_missing_session_is_created_in_the_current_project(cx: &mut gpui::TestAppContext) {
    let (window, previous, _) = super::tests::window(cx);
    let (_dir, root) = vault("Note body\n");
    connect(window, &root, cx);
    let mut visual = open_note(window, cx);
    window
        .update(&mut visual, |shell, _, _| shell.workspace.active = None)
        .unwrap();
    send(window, &mut visual);
    window
        .update(&mut visual, |shell, _, cx| {
            let id = shell.workspace.active.expect("new session");
            assert_ne!(id, previous);
            let view = shell.sessions[&id].read(cx);
            assert_eq!(view.summary.cwd, shell.workspace.project);
            assert!(view.input.read(cx).content.contains("Knowledge source:"));
            assert_eq!(view.attachment_paths().len(), 1);
            assert_eq!(view.attachment_paths()[0].file_name().unwrap(), "note.md");
        })
        .unwrap();
}

#[gpui::test]
fn a_rejected_note_leaves_every_composer_unchanged(cx: &mut gpui::TestAppContext) {
    let (window, _, _) = super::tests::window(cx);
    let (_dir, root) = vault(" \n");
    connect(window, &root, cx);
    let mut visual = open_note(window, cx);
    let before = window
        .update(&mut visual, |shell, _, cx| {
            shell
                .sessions
                .iter()
                .map(|(id, view)| (*id, view.read(cx).input.read(cx).content.to_string()))
                .collect::<Vec<_>>()
        })
        .unwrap();
    send(window, &mut visual);
    assert!(visual.debug_bounds("knowledge-context-error").is_some());
    window
        .update(&mut visual, |shell, _, cx| {
            assert_eq!(shell.active_app_view, Some(app_views::AppView::Knowledge));
            for (id, draft) in before {
                assert_eq!(
                    shell.sessions[&id].read(cx).input.read(cx).content.as_ref(),
                    draft
                );
                assert!(shell.sessions[&id].read(cx).attachment_paths().is_empty());
            }
        })
        .unwrap();
}

#[gpui::test]
fn knowledge_refreshes_while_visible_and_on_activation_only(cx: &mut gpui::TestAppContext) {
    let (window, _, _) = super::tests::window(cx);
    let (_dir, root) = vault("Note body\n");
    connect(window, &root, cx);
    let mut visual = open_note(window, cx);
    let open_scans = scans(window, &mut visual);
    visual.executor().advance_clock(Duration::from_secs(30));
    visual.run_until_parked();
    assert!(scans(window, &mut visual) > open_scans);
    let ticking = scans(window, &mut visual);
    visual.simulate_keystrokes("escape");
    visual.run_until_parked();
    visual.executor().advance_clock(Duration::from_secs(90));
    visual.run_until_parked();
    assert_eq!(scans(window, &mut visual), ticking);

    window
        .update(&mut visual, |shell, window, cx| {
            shell.open_knowledge(window, cx)
        })
        .unwrap();
    visual.run_until_parked();
    let shown = scans(window, &mut visual);
    assert!(shown > ticking);
    visual.deactivate_window();
    window
        .update(&mut visual, |_, window, _| window.activate_window())
        .unwrap();
    visual.run_until_parked();
    assert!(scans(window, &mut visual) > shown);
    let active = scans(window, &mut visual);
    visual.simulate_keystrokes("escape");
    visual.run_until_parked();
    visual.deactivate_window();
    window
        .update(&mut visual, |_, window, _| window.activate_window())
        .unwrap();
    visual.run_until_parked();
    assert_eq!(scans(window, &mut visual), active);
}
