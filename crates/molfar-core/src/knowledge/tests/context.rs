use super::super::*;
use std::path::PathBuf;

fn connection(root: &str) -> VaultConnection {
    VaultConnection {
        id: "vault".into(),
        root: root.into(),
        name: "My vault".into(),
    }
}

fn document(path: &str, body: &str, revision: &str) -> VaultDocument {
    VaultDocument {
        path: path.into(),
        body: body.into(),
        revision: revision.into(),
    }
}

#[test]
fn empty_wins_then_size_then_a_missing_revision() {
    let connection = connection("/vault");
    let empty = document("Projects/Guide.md", " \n\t", "");
    assert_eq!(
        knowledge_context(&connection, &empty).unwrap_err(),
        "This note is empty. Add content before sending it to an agent."
    );
    let oversized = document(
        "Projects/Guide.md",
        &"x".repeat(MAX_KNOWLEDGE_CONTEXT_BYTES + 1),
        "",
    );
    assert_eq!(
        knowledge_context(&connection, &oversized).unwrap_err(),
        "This note exceeds the 128 KiB context limit. Choose a smaller note."
    );
    let unsaved = document("Projects/Guide.md", "Body", "");
    assert_eq!(
        knowledge_context(&connection, &unsaved).unwrap_err(),
        "This note has no saved revision."
    );
    let missing_path = document("", "Body", "sha");
    assert_eq!(
        knowledge_context(&connection, &missing_path).unwrap_err(),
        "This note has no saved revision."
    );
}

#[test]
fn the_limit_is_utf8_bytes() {
    let connection = connection("/vault");
    let exact = "é".repeat(MAX_KNOWLEDGE_CONTEXT_BYTES / 2);
    assert_eq!(exact.len(), MAX_KNOWLEDGE_CONTEXT_BYTES);
    assert!(knowledge_context(&connection, &document("a.md", &exact, "sha")).is_ok());
    let over = format!("{exact}x");
    assert_eq!(over.len(), MAX_KNOWLEDGE_CONTEXT_BYTES + 1);
    assert!(
        knowledge_context(&connection, &document("a.md", &over, "sha"))
            .unwrap_err()
            .contains("128 KiB")
    );
}

#[test]
fn the_file_path_trims_separators_and_the_title_is_the_stem() {
    let context = knowledge_context(
        &connection("C:\\vault\\"),
        &document("\\Notes/Guide.MD", "Body", "sha"),
    )
    .unwrap();
    let mut expected = PathBuf::from("C:\\vault");
    expected.push("Notes");
    expected.push("Guide.MD");
    assert_eq!(context.file_path, expected);
    assert_eq!(context.title, "Guide");

    let markdown = knowledge_context(
        &connection("/vault///"),
        &document("/folder/Note.MarkDown", "Body", "sha"),
    )
    .unwrap();
    assert_eq!(
        markdown.file_path,
        PathBuf::from("/vault/folder/Note.MarkDown")
    );
    assert_eq!(markdown.title, "Note");

    let bare = knowledge_context(&connection("/vault"), &document(".md", "Body", "sha")).unwrap();
    assert_eq!(bare.title, ".md");
}

#[test]
fn the_reference_escapes_quotes_and_keeps_the_body_out() {
    let context = knowledge_context(
        &connection("/vault"),
        &document("say \"hi\".md", "Secret body", "rev"),
    )
    .unwrap();
    let reference = context_reference(&context);
    assert!(reference.contains(
        "Knowledge note attached as a file (read it from disk or the attachment; do not expect the body inline)."
    ));
    let file_line = reference
        .lines()
        .find(|line| line.starts_with("File: "))
        .unwrap();
    let parsed: String =
        serde_json::from_str(file_line.trim_start_matches("File: ").trim()).unwrap();
    let mut expected = PathBuf::from("/vault");
    expected.push("say \"hi\".md");
    assert_eq!(PathBuf::from(parsed), expected);
    assert!(reference.contains(
        "Knowledge source: {\"vault\":\"My vault\",\"path\":\"say \\\"hi\\\".md\",\"revision\":\"rev\"}"
    ));
    assert!(!reference.contains("Secret body"));
}

#[test]
fn prepare_prompt_references_the_file_and_refuses_changed_bytes() {
    let fixture = super::Fixture::new();
    fixture.write("Guide.md", "Secret body\n");
    let connection = fixture.connection();
    let root = PathBuf::from(&connection.root);
    let document = super::super::documents::read(&root, "Guide.md").unwrap();
    let context = knowledge_context(&connection, &document).unwrap();
    let reference = context_reference(&context);
    let prompt = crate::composer::prepare_prompt(
        &reference,
        &connection.root,
        std::slice::from_ref(&context.file_path),
    )
    .unwrap();
    assert!(!prompt.contains("<attached_file>"));
    assert!(!prompt.contains("Secret body"));
    assert!(prompt.contains("read it from disk or the attachment"));
    std::fs::write(&context.file_path, "Changed body\n").unwrap();
    let error = crate::composer::prepare_prompt(
        &reference,
        &connection.root,
        std::slice::from_ref(&context.file_path),
    )
    .unwrap_err();
    assert_eq!(
        error,
        "This note changed on disk. Add it to the chat again before sending."
    );
    assert!(!error.contains("Changed body"));
}

#[test]
fn a_second_reference_replaces_the_revision() {
    let first = knowledge_context(
        &connection("/vault"),
        &document("Guide.md", "Body", "rev-1"),
    )
    .unwrap();
    let second = knowledge_context(
        &connection("/vault"),
        &document("Guide.md", "Body", "rev-2"),
    )
    .unwrap();
    let draft = format!("Hello\n\n{}", context_reference(&first));
    let next = upsert_reference(&draft, &context_reference(&second));
    assert_eq!(next.matches("Knowledge source:").count(), 1);
    assert!(next.contains("rev-2"));
    assert!(!next.contains("rev-1"));
    assert!(next.starts_with("Hello"));
}

#[test]
fn a_canonical_vault_path_passes_attachment_validation() {
    let fixture = super::Fixture::new();
    fixture.write("Notes/Guide.md", "Body\n");
    let connection = fixture.connection();
    let root = PathBuf::from(&connection.root);
    let document = super::super::documents::read(&root, "Notes/Guide.md").unwrap();
    let context = knowledge_context(&connection, &document).unwrap();
    crate::composer::validate_attachments(std::slice::from_ref(&context.file_path)).unwrap();
    #[cfg(windows)]
    {
        let text = context.file_path.to_string_lossy();
        assert!(!text.contains('/'), "{text}");
        assert!(text.starts_with(r"\\?\"), "{text}");
    }
}

#[test]
fn a_posix_root_stays_absolute() {
    let context = knowledge_context(&connection("/"), &document("note.md", "Body", "rev")).unwrap();
    assert!(context.file_path.has_root());
    assert_eq!(context.file_path.file_name().unwrap(), "note.md");
    assert_ne!(context.file_path, PathBuf::from("note.md"));
}

#[test]
fn a_second_note_is_appended_and_ordinary_text_stays() {
    let guide =
        knowledge_context(&connection("/vault"), &document("Guide.md", "Body", "a")).unwrap();
    let other =
        knowledge_context(&connection("/vault"), &document("Other.md", "Body", "b")).unwrap();
    let prose = "Please keep this Knowledge note attached as a file in the draft.";
    let draft = format!("{prose}\n\n{}", context_reference(&guide));
    let next = upsert_reference(&draft, &context_reference(&other));
    assert!(next.contains(prose));
    assert!(next.contains("Guide.md"));
    assert!(next.contains("Other.md"));
    assert_eq!(next.matches("Knowledge source:").count(), 2);
}

#[test]
fn a_retained_copy_and_a_cleared_draft_still_use_the_vault_file() {
    let fixture = super::Fixture::new();
    fixture.write("Guide.md", "Secret body\n");
    let connection = fixture.connection();
    let root = PathBuf::from(&connection.root);
    let document = super::super::documents::read(&root, "Guide.md").unwrap();
    let context = knowledge_context(&connection, &document).unwrap();
    let note = note_identity(&context);
    let directory = std::env::temp_dir().join(format!("molfar-retain-{}", std::process::id()));
    let mut state = crate::follow_up::State {
        messages: vec![crate::follow_up::Message {
            attachments: vec![note.file.clone()],
            knowledge: vec![note.clone()],
            ..Default::default()
        }],
        ..Default::default()
    };
    state.retain_attachments(1, Some(&directory)).unwrap();
    let retained = state.messages[0].knowledge[0].clone();
    assert_ne!(retained.file, context.file_path);
    let prompt = crate::provider::prepare_with_notes(
        crate::provider::Kind::Omp,
        "/omp:plan leave the body out",
        &connection.root,
        std::slice::from_ref(&retained.file),
        std::slice::from_ref(&retained),
    )
    .unwrap();
    assert_eq!(prompt, "/plan leave the body out");
    assert!(!prompt.contains("Secret body"));
    fixture.write("Guide.md", "Changed body\n");
    let error = crate::composer::prepare_with_notes(
        "",
        &connection.root,
        std::slice::from_ref(&retained.file),
        std::slice::from_ref(&retained),
    )
    .unwrap_err();
    assert_eq!(
        error,
        "This note changed on disk. Add it to the chat again before sending."
    );
    let _ = std::fs::remove_dir_all(&directory);
}
