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
    assert_eq!(context.file_path, PathBuf::from("C:\\vault/Notes/Guide.MD"));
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
    assert!(reference.contains("File: \"/vault/say \\\"hi\\\".md\""));
    assert!(reference.contains(
        "Knowledge source: {\"vault\":\"My vault\",\"path\":\"say \\\"hi\\\".md\",\"revision\":\"rev\"}"
    ));
    assert!(!reference.contains("Secret body"));
}
