use super::desktop_database;
use std::path::{Component, Path, PathBuf};

#[test]
fn native_identity_and_desktop_database_match_molfar_contracts() {
    assert_eq!(crate::app_update::APP_ID, "com.molfar.native");
    assert!(desktop_database().ends_with("com.molfar.desktop/molfar.db"));
}

#[test]
fn identifiers_that_existing_installs_depend_on_are_unchanged() {
    for (source, identifier) in [
        (
            include_str!("../secrets/mod.rs"),
            r#"const SERVICE: &str = "com.molfar.secrets";"#,
        ),
        (include_str!("../mobile/host.rs"), r#""com.molfar.mobile""#),
        (
            include_str!("../../../molfar-gpui/src/main.rs"),
            r#"base.join("com.molfar.native")"#,
        ),
        (
            include_str!("../../../molfar-gpui/src/main.rs"),
            "<key>MolfarDataMode</key>",
        ),
        (
            include_str!("../../../molfar-gpui/Cargo.toml"),
            r#"name = "molfar-native""#,
        ),
    ] {
        assert!(source.contains(identifier), "{identifier} changed");
    }
}

fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => (),
            other => out.push(other),
        }
    }
    out
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            if name != "target" && name != "vendor" && name != "node_modules" {
                sources(&path, out);
            }
        } else if path
            .extension()
            .is_some_and(|ext| ext == "rs" || ext == "toml")
        {
            out.push(path);
        }
    }
}

#[test]
fn native_crates_read_no_files_from_the_retired_desktop_tree() {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let crates = normalize(&crate_dir.join(".."));
    let root = normalize(&crates.join(".."));
    let retired = ["src", "-tauri"].concat();
    let retired_dirs = [root.join("src"), root.join(&retired)];
    let mut files = Vec::new();
    for name in ["molfar-core", "molfar-gpui", "mobile-link"] {
        sources(&crates.join(name), &mut files);
    }
    let mut violations = Vec::new();
    for file in files {
        let owner = crates.join(
            file.strip_prefix(&crates)
                .unwrap()
                .components()
                .next()
                .unwrap(),
        );
        let toml = file.extension().is_some_and(|ext| ext == "toml");
        let code: String = std::fs::read_to_string(&file)
            .unwrap()
            .lines()
            .filter(|line| {
                let line = line.trim_start();
                !line.starts_with("//") && !(toml && line.starts_with('#'))
            })
            .flat_map(|line| [line, "\n"])
            .collect();
        let escapes = |literal: &str| {
            let relative = literal.trim_start_matches('/');
            if !relative.starts_with("..") {
                return false;
            }
            [owner.as_path(), file.parent().unwrap()]
                .iter()
                .any(|base| {
                    let target = normalize(&base.join(relative));
                    retired_dirs.iter().any(|dir| target.starts_with(dir))
                })
        };
        for literal in code.split('"').skip(1).step_by(2).filter(|l| escapes(l)) {
            violations.push(format!("{}: reads {literal}", file.display()));
        }
        if code.contains(&retired) {
            violations.push(format!(
                "{}: mentions {retired} outside comments",
                file.display()
            ));
        }
    }
    assert!(violations.is_empty(), "{}", violations.join("\n"));
}
