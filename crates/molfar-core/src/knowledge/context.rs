//! A vault note prepared for the composer: the file on disk, plus a short
//! reference the draft can carry when the harness has no attachment.
use super::constants::MAX_KNOWLEDGE_CONTEXT_BYTES;
use super::types::{VaultConnection, VaultDocument};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const EMPTY: &str = "This note is empty. Add content before sending it to an agent.";
const OVERSIZED: &str = "This note exceeds the 128 KiB context limit. Choose a smaller note.";
const UNSAVED: &str = "This note has no saved revision.";

/// Vault identity that stays with a composer chip after the draft text changes
/// or the file is copied into the queued-message store.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteIdentity {
    pub file: PathBuf,
    pub vault: String,
    pub root: String,
    pub path: String,
    pub revision: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnowledgeContext {
    pub file_path: PathBuf,
    pub title: String,
    pub vault: String,
    pub root: String,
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
        file_path: vault_file_path(&connection.root, &document.path)?,
        title: title_stem(&document.path),
        vault: connection.name.clone(),
        root: connection.root.clone(),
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

fn vault_file_path(root: &str, path: &str) -> Result<PathBuf, String> {
    let relative = path.trim_start_matches(['/', '\\']);
    if relative.is_empty() {
        return Err("An unambiguous vault-relative path is required.".into());
    }
    let mut file = vault_root_buf(root);
    for component in relative.split(['/', '\\']) {
        if component.is_empty() || component == "." || component == ".." {
            return Err("Path is outside the visible vault.".into());
        }
        file.push(component);
    }
    Ok(file)
}

fn vault_root_buf(root: &str) -> PathBuf {
    if root == "/" || root == "\\" {
        PathBuf::from(root)
    } else {
        PathBuf::from(root.trim_end_matches(['/', '\\']))
    }
}

pub fn note_identity(context: &KnowledgeContext) -> NoteIdentity {
    NoteIdentity {
        file: context.file_path.clone(),
        vault: context.vault.clone(),
        root: context.root.clone(),
        path: context.path.clone(),
        revision: context.revision.clone(),
    }
}

/// Re-reads the original vault file named by `note`. The chip path may be a
/// retained copy and is not inlined.
pub fn deliver_note(note: &NoteIdentity) -> Result<String, String> {
    let root = vault_root_buf(&note.root);
    let resolved = super::paths::resolve(&root, &note.path)?;
    let document = super::documents::read(&root, &note.path)?;
    if document.revision != note.revision {
        return Err(CHANGED.into());
    }
    Ok(format!(
        "Attached file: {} (read it from disk or the attachment; do not expect the body inline).",
        resolved.display()
    ))
}

const INTRO: &str = "Knowledge note attached as a file";
const CHANGED: &str = "This note changed on disk. Add it to the chat again before sending.";

/// Replaces an existing knowledge reference, or appends one as its own paragraph.
pub fn upsert_reference(draft: &str, reference: &str) -> String {
    if let Some(updated) = replace_reference(draft, reference) {
        return updated;
    }
    let trimmed = draft.trim_end();
    if trimmed.is_empty() {
        reference.to_string()
    } else {
        format!("{trimmed}\n\n{reference}")
    }
}

/// File-reference line for a knowledge attachment, or `None` when `path` is not one.
/// A matching reference whose bytes changed is an error and is not inlined.
pub fn prompt_line(draft: &str, attachment: &Path) -> Result<Option<String>, String> {
    let Some(reference) = reference_for(draft, attachment) else {
        return Ok(None);
    };
    let root = vault_root(attachment, &reference.relative)?;
    let resolved = super::paths::resolve(&root, &reference.relative)?;
    let attached = attachment
        .canonicalize()
        .map_err(|error| error.to_string())?;
    if resolved != attached {
        return Err("The knowledge file no longer matches its reference.".into());
    }
    let document = super::documents::read(&root, &reference.relative)?;
    if document.revision != reference.revision {
        return Err(CHANGED.into());
    }
    Ok(Some(format!(
        "Attached file: {} (read it from disk or the attachment; do not expect the body inline).",
        attachment.display()
    )))
}

struct Reference {
    relative: String,
    revision: String,
}

fn reference_for(draft: &str, attachment: &Path) -> Option<Reference> {
    let lines: Vec<&str> = draft.lines().collect();
    for (index, line) in lines.iter().enumerate() {
        let Some(json) = line.strip_prefix("File: ") else {
            continue;
        };
        let Ok(file) = serde_json::from_str::<String>(json.trim()) else {
            continue;
        };
        if Path::new(&file) != attachment {
            continue;
        }
        let source = lines.get(index + 1)?.strip_prefix("Knowledge source: ")?;
        let value: serde_json::Value = serde_json::from_str(source.trim()).ok()?;
        let relative = value.get("path")?.as_str()?.to_string();
        let revision = value.get("revision")?.as_str()?.to_string();
        return Some(Reference { relative, revision });
    }
    None
}

fn vault_root(file: &Path, relative: &str) -> Result<PathBuf, String> {
    let mut root = file.to_path_buf();
    for _ in relative
        .split('/')
        .filter(|component| !component.is_empty())
    {
        if !root.pop() {
            return Err("The knowledge file is outside its vault.".into());
        }
    }
    root.canonicalize().map_err(|error| error.to_string())
}

fn replace_reference(draft: &str, reference: &str) -> Option<String> {
    let target = file_path_of(reference)?;
    let lines: Vec<&str> = draft.split_inclusive('\n').collect();
    let mut index = 0;
    while index + 2 < lines.len() {
        let intro = lines[index].trim_end_matches(['\n', '\r']);
        let file = lines[index + 1].trim_end_matches(['\n', '\r']);
        let source = lines[index + 2].trim_end_matches(['\n', '\r']);
        if intro.starts_with(INTRO)
            && file.starts_with("File: ")
            && source.starts_with("Knowledge source: ")
            && file_path_of(file) == Some(target.clone())
        {
            let mut next = String::new();
            for line in &lines[..index] {
                next.push_str(line);
            }
            if next.ends_with("\n\n") {
                next.push_str(reference.trim());
            } else if next.ends_with('\n') {
                next.push('\n');
                next.push_str(reference.trim());
            } else if !next.is_empty() {
                next.push_str("\n\n");
                next.push_str(reference.trim());
            } else {
                next.push_str(reference.trim());
            }
            let mut tail = String::new();
            for line in &lines[index + 3..] {
                tail.push_str(line);
            }
            if !tail.is_empty() {
                if !next.ends_with('\n') {
                    next.push('\n');
                }
                next.push_str(tail.trim_start_matches('\n'));
            }
            return Some(next);
        }
        index += 1;
    }
    None
}

pub fn remove_reference(draft: &str, file: &Path) -> String {
    let lines: Vec<&str> = draft.split_inclusive('\n').collect();
    let mut index = 0;
    while index + 2 < lines.len() {
        let intro = lines[index].trim_end_matches(['\n', '\r']);
        let file_line = lines[index + 1].trim_end_matches(['\n', '\r']);
        let source = lines[index + 2].trim_end_matches(['\n', '\r']);
        if intro.starts_with(INTRO)
            && file_line.starts_with("File: ")
            && source.starts_with("Knowledge source: ")
            && file_path_of(file_line).as_deref() == Some(file)
        {
            let mut next = String::new();
            for line in &lines[..index] {
                next.push_str(line);
            }
            for line in &lines[index + 3..] {
                next.push_str(line);
            }
            return next.trim().to_string();
        }
        index += 1;
    }
    draft.to_string()
}

fn file_path_of(text: &str) -> Option<PathBuf> {
    let line = text.lines().find(|line| line.starts_with("File: "))?;
    serde_json::from_str::<String>(line.trim_start_matches("File: ").trim())
        .ok()
        .map(PathBuf::from)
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
