//! Native metadata lives separately from the desktop schema. Updating one key
//! must not clone, serialize and fsync every cached app result under the Store
//! mutex. SQLite commits only the changed key and retains durable receipts.
use super::{parse, sql};
use crate::desktop_preferences::DesktopPreferences;
use rusqlite::{params, Connection, OpenFlags, Transaction, TransactionBehavior};
use std::{collections::BTreeMap, path::Path};

type Snapshot = BTreeMap<String, String>;

fn legacy(path: &Path) -> Result<Snapshot, String> {
    if path
        .file_name()
        .is_none_or(|name| name != "molfar.db.gpui.json")
    {
        return Ok(BTreeMap::new());
    }

    match std::fs::read_to_string(path) {
        Ok(raw) => parse(&raw),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(error) => Err(error.to_string()),
    }
}

pub(super) fn open(
    database: &Path,
    read_only: bool,
) -> Result<(Snapshot, Option<Connection>), String> {
    if database == Path::new(":memory:") {
        return Ok((BTreeMap::new(), None));
    }
    let name = database.file_name().unwrap_or_default().to_string_lossy();
    let path = database.with_file_name(format!("{name}.native.sqlite3"));
    let old_path = database.with_file_name(format!("{name}.gpui.json"));
    if read_only && !path.exists() {
        return Ok((legacy(&old_path)?, None));
    }
    if !read_only {
        // Match the old metadata file's permissions before storing any values.
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&path) {
            Ok(_) => (),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => (),
            Err(error) => return Err(error.to_string()),
        }
    }
    let flags = if read_only {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    } else {
        OpenFlags::SQLITE_OPEN_READ_WRITE
    };
    let conn = sql(Connection::open_with_flags(&path, flags))?;
    sql(conn.busy_timeout(std::time::Duration::from_secs(5)))?;
    let version: i64 = sql(conn.query_row("PRAGMA user_version", [], |row| row.get(0)))?;
    if version > 1 {
        return Err(format!("Unsupported native settings version: {version}"));
    }
    if read_only && version == 0 {
        // An interrupted initial import has not replaced the legacy snapshot.
        return Ok((legacy(&old_path)?, None));
    }
    if !read_only {
        sql(conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;"))?;
        if version == 0 {
            // Another native window may have finished the import while this
            // connection waited. Acquire the writer before checking its marker.
            let tx = sql(Transaction::new_unchecked(
                &conn,
                TransactionBehavior::Immediate,
            ))?;
            let version: i64 = sql(tx.query_row("PRAGMA user_version", [], |row| row.get(0)))?;
            if version == 0 {
                let values = legacy(&old_path)?;
                sql(tx.execute_batch(
                    "CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);",
                ))?;
                {
                    let mut insert =
                        sql(tx.prepare("INSERT INTO settings(key,value) VALUES(?1,?2)"))?;
                    for (key, value) in &values {
                        sql(insert.execute(params![key, value]))?;
                    }
                }
                // The marker and all imported keys commit together. Keep the old
                // file untouched as a backup, but never re-import stale values.
                sql(tx.execute_batch("PRAGMA user_version=1;"))?;
                sql(tx.commit())?;
                return Ok((values, Some(conn)));
            }
        }
    }
    let values = {
        let mut query = sql(conn.prepare("SELECT key,value FROM settings"))?;
        let values = sql(query.query_map([], |row| Ok((row.get(0)?, row.get(1)?))))?;
        sql(values.collect())?
    };
    Ok((values, Some(conn)))
}

/// The desktop webview is never written again once Tauri is gone, so its
/// preferences are imported once and the sidecar copy is authoritative after.
const DESKTOP_PREFERENCES: &str = "desktop-webview-preferences.v1";

pub(super) fn desktop_preferences(
    values: &mut Snapshot,
    conn: Option<&Connection>,
    load: &dyn Fn() -> DesktopPreferences,
) -> Result<DesktopPreferences, String> {
    if let Some(saved) = values
        .get(DESKTOP_PREFERENCES)
        .and_then(|raw| serde_json::from_str(raw).ok())
    {
        return Ok(saved);
    }
    let loaded = load();
    // An empty read may be a transient lock rather than a missing profile.
    if !loaded.is_available() {
        return Ok(loaded);
    }
    if let Some(conn) = conn {
        let raw = serde_json::to_string(&loaded).map_err(|e| e.to_string())?;
        sql(conn.execute(
            "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![DESKTOP_PREFERENCES, raw],
        ))?;
        values.insert(DESKTOP_PREFERENCES.into(), raw);
    }
    Ok(loaded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    #[test]
    fn legacy_settings_and_large_receipts_import_once_without_changing_desktop_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("molfar.db");
        drop(Store::open_desktop(&path).unwrap());
        // Exercise a legacy installation, before the sidecar existed.
        std::fs::remove_file(dir.path().join("molfar.db.native.sqlite3")).unwrap();
        let old = dir.path().join("molfar.db.gpui.json");
        let receipt = "large result".repeat(100_000);
        let values = BTreeMap::from([
            ("workspace", "saved tabs"),
            ("familiar-app-receipt:1:request", receipt.as_str()),
        ]);
        let original = serde_json::to_vec(&values).unwrap();
        std::fs::write(&old, &original).unwrap();
        let desktop = std::fs::read(&path).unwrap();
        let store = Store::open_desktop(&path).unwrap();
        assert_eq!(
            store.setting("workspace").unwrap().as_deref(),
            Some("saved tabs")
        );
        assert_eq!(
            store.setting("familiar-app-receipt:1:request").unwrap(),
            Some(receipt.clone())
        );
        store.save_setting("workspace", "new tabs").unwrap();
        drop(store);
        assert_eq!(std::fs::read(&old).unwrap(), original);
        assert_eq!(std::fs::read(&path).unwrap(), desktop);
        let reopened = Store::open_desktop(&path).unwrap();
        assert_eq!(
            reopened.setting("workspace").unwrap().as_deref(),
            Some("new tabs")
        );
        assert_eq!(
            reopened.setting("familiar-app-receipt:1:request").unwrap(),
            Some(receipt)
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(dir.path().join("molfar.db.native.sqlite3"))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
        }
    }

    fn webview() -> DesktopPreferences {
        DesktopPreferences::from_values(&[(
            "molfar.recentProjects",
            serde_json::json!([{"path":"/work/alpha"}, {"path":"/work/beta"}]),
        )])
    }

    fn unread() -> DesktopPreferences {
        panic!("the webview was read after the import")
    }

    #[test]
    fn desktop_preferences_import_once_and_never_read_the_webview_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("molfar.db");
        let (mut values, conn) = open(&path, false).unwrap();
        let imported = desktop_preferences(&mut values, conn.as_ref(), &webview).unwrap();
        assert_eq!(imported, webview());
        drop(conn);
        for read_only in [false, true] {
            let (mut values, conn) = open(&path, read_only).unwrap();
            let reopened = desktop_preferences(&mut values, conn.as_ref(), &unread).unwrap();
            assert_eq!(reopened, webview());
        }
    }

    #[test]
    fn an_empty_webview_read_is_not_recorded_so_a_later_launch_still_imports() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("molfar.db");
        let (mut values, conn) = open(&path, false).unwrap();
        let empty =
            desktop_preferences(&mut values, conn.as_ref(), &DesktopPreferences::default).unwrap();
        assert!(!empty.is_available());
        drop(conn);
        let (mut values, conn) = open(&path, false).unwrap();
        assert_eq!(
            desktop_preferences(&mut values, conn.as_ref(), &webview).unwrap(),
            webview()
        );
    }

    #[test]
    fn a_damaged_import_is_replaced_by_a_fresh_webview_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("molfar.db");
        let (_, conn) = open(&path, false).unwrap();
        conn.unwrap()
            .execute(
                "INSERT INTO settings(key,value) VALUES(?1,'not json')",
                [DESKTOP_PREFERENCES],
            )
            .unwrap();
        let (mut values, conn) = open(&path, false).unwrap();
        assert_eq!(
            desktop_preferences(&mut values, conn.as_ref(), &webview).unwrap(),
            webview()
        );
        drop(conn);
        let (mut values, conn) = open(&path, false).unwrap();
        assert_eq!(
            desktop_preferences(&mut values, conn.as_ref(), &unread).unwrap(),
            webview()
        );
    }

    #[test]
    fn first_launch_imports_and_a_saved_workspace_reopens_without_duplicates() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("molfar.db");
        drop(Store::open_desktop(&path).unwrap());
        let store = Store::open_desktop_with_for_test(&path, false, &webview, &[]).unwrap();
        let first = store.ui_state().unwrap().unwrap();
        store.save_ui_state(&first).unwrap();
        drop(store);
        for _ in 0..2 {
            let store = Store::open_desktop_with_for_test(&path, false, &unread, &[]).unwrap();
            let state: serde_json::Value =
                serde_json::from_str(&store.ui_state().unwrap().unwrap()).unwrap();
            assert_eq!(
                state["projects"],
                serde_json::json!(["/work/alpha", "/work/beta"])
            );
            store.save_ui_state(&state.to_string()).unwrap();
        }
    }

    #[test]
    fn a_read_only_open_before_the_import_reads_without_writing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("molfar.db");
        drop(Store::open_desktop(&path).unwrap());
        let reader = Store::open_desktop_with_for_test(&path, true, &webview, &[]).unwrap();
        assert_eq!(reader.desktop_preferences().unwrap(), &webview());
        drop(reader);
        let (values, _) = open(&path, true).unwrap();
        assert!(!values.contains_key(DESKTOP_PREFERENCES));
    }

    #[test]
    fn small_updates_do_not_rewrite_large_cached_results_and_unchanged_saves_do_not_write() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open_desktop(&dir.path().join("molfar.db")).unwrap();
        store
            .save_setting("familiar-app-receipt:1:large", &"x".repeat(10_000_000))
            .unwrap();
        let conn = store.shared.as_ref().unwrap().extras_db.as_ref().unwrap();
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
            .unwrap();
        let wal = dir.path().join("molfar.db.native.sqlite3-wal");
        for i in 0..10 {
            store.save_setting("workspace", &i.to_string()).unwrap();
        }
        let bytes = std::fs::metadata(&wal).unwrap().len();
        assert!(bytes < 100_000, "ten tiny updates wrote {bytes} bytes");
        let changes = conn.total_changes();
        store.save_setting("workspace", "9").unwrap();
        assert_eq!(conn.total_changes(), changes);
        assert_eq!(std::fs::metadata(&wal).unwrap().len(), bytes);
    }

    #[test]
    fn failed_save_preserves_the_committed_cache_and_can_be_retried() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open_desktop(&dir.path().join("molfar.db")).unwrap();
        store.save_setting("workspace", "old").unwrap();
        let conn = store.shared.as_ref().unwrap().extras_db.as_ref().unwrap();
        conn.execute_batch("PRAGMA query_only=ON").unwrap();
        assert!(store.save_setting("workspace", "new").is_err());
        assert_eq!(store.setting("workspace").unwrap().as_deref(), Some("old"));
        conn.execute_batch("PRAGMA query_only=OFF").unwrap();
        store.save_setting("workspace", "new").unwrap();
        assert_eq!(store.setting("workspace").unwrap().as_deref(), Some("new"));
    }

    #[test]
    fn read_only_legacy_access_does_not_create_or_import_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("molfar.db");
        let old = dir.path().join("molfar.db.gpui.json");
        std::fs::write(&old, r#"{"workspace":"saved"}"#).unwrap();
        let (values, conn) = open(&path, true).unwrap();
        assert_eq!(values["workspace"], "saved");
        assert!(conn.is_none());
        assert!(!dir.path().join("molfar.db.native.sqlite3").exists());
        assert_eq!(
            std::fs::read_to_string(&old).unwrap(),
            r#"{"workspace":"saved"}"#
        );
    }

    #[test]
    fn read_only_reopen_sees_current_settings_and_refuses_writes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("molfar.db");
        let store = Store::open_desktop(&path).unwrap();
        store.save_setting("workspace", "current").unwrap();
        let reader = Store::read_desktop(&path).unwrap();
        assert_eq!(
            reader.setting("workspace").unwrap().as_deref(),
            Some("current")
        );
        assert!(reader.save_setting("workspace", "wrong").is_err());
    }

    #[test]
    fn failed_import_is_retryable_without_losing_legacy_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("molfar.db");
        let old = dir.path().join("molfar.db.gpui.json");
        std::fs::write(&old, "invalid JSON").unwrap();
        assert!(open(&path, false).is_err());
        assert_eq!(std::fs::read_to_string(&old).unwrap(), "invalid JSON");
        std::fs::write(&old, r#"{"workspace":"recovered"}"#).unwrap();
        assert_eq!(open(&path, false).unwrap().0["workspace"], "recovered");
    }
}

#[cfg(test)]
mod isolation_tests {
    #[test]
    fn legacy_import_only_accepts_the_molfar_database_sidecar() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("foreign.db.gpui.json");
        std::fs::write(&path, r#"{"workspace":"private"}"#).unwrap();
        assert!(super::legacy(&path).unwrap().is_empty());
    }
}
