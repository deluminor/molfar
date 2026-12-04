//! A vault note prepared for the composer: the file on disk, plus a short
//! reference the draft can carry when the harness has no attachment.
use super::constants::MAX_KNOWLEDGE_CONTEXT_BYTES;
use super::types::{VaultConnection, VaultDocument};
use serde::Serialize;
use std::path::PathBuf;

const EMPTY: &str = "This note is empty. Add content before sending it to an agent.";
const OVERSIZED: &str = "This note exceeds the 128 KiB context limit. Choose a smaller note.";
const UNSAVED: &str = "This note has no saved revision.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnowledgeContext {
    pub file_path: PathBuf,
    pub title: String,
    pub vault: String,
    pub path: String,
    pub revision: String,
}

#[derive(Serialize)]
struct Source<'a> {
    vault: &'a str,
    path: &'a str,
    revision: &'a str,
}

pub fn knowledge_context(
    connection: &VaultConnection,
    document: &VaultDocument,
) -> Result<KnowledgeContext, String> {
    if document.body.trim().is_empty() {
        return Err(EMPTY.into());
    }
    if document.body.len() > MAX_KNOWLEDGE_CONTEXT_BYTES {
        return Err(OVERSIZED.into());
    }
    if document.revision.is_empty() || document.path.is_empty() {
        return Err(UNSAVED.into());
    }
    Ok(KnowledgeContext {
        file_path: vault_file_path(&connection.root, &document.path),
        title: title_stem(&document.path),
        vault: connection.name.clone(),
        path: document.path.clone(),
        revision: document.revision.clone(),
    })
}

pub fn context_reference(context: &KnowledgeContext) -> String {
    let file = serde_json::to_string(&context.file_path.to_string_lossy().into_owned())
        .expect("vault file path is a string");
    let source = serde_json::to_string(&Source {
        vault: &context.vault,
        path: &context.path,
        revision: &context.revision,
    })
    .expect("knowledge source is a string");
    format!(
        "Knowledge note attached as a file (read it from disk or the attachment; do not expect the body inline).\nFile: {file}\nKnowledge source: {source}"
    )
}

fn vault_file_path(root: &str, path: &str) -> PathBuf {
    let base = root.trim_end_matches(['/', '\\']);
    let relative = path.trim_start_matches(['/', '\\']);
    PathBuf::from(format!("{base}/{relative}"))
}

fn title_stem(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    let stem = strip_markdown(name);
    if stem.is_empty() {
        path.to_string()
    } else {
        stem.to_string()
    }
}

fn strip_markdown(name: &str) -> &str {
    let lower = name.to_ascii_lowercase();
    for suffix in [".markdown", ".md"] {
        if lower.ends_with(suffix) {
            return &name[..name.len() - suffix.len()];
        }
    }
    name
}
