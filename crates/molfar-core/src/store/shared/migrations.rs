//! Versions continue the desktop app's `schema_migrations` numbering.
use super::sql;
use rusqlite::{params, Connection, Transaction, TransactionBehavior};
use std::path::{Path, PathBuf};

/// Files older than the desktop's final schema were never fully migrated by
/// the desktop app. Native migrations extend only a complete schema and leave
/// older files exactly as they are.
const DESKTOP_SCHEMA: i64 = 19;

pub(super) const MIGRATIONS: &[(i64, &str)] = &[];

pub(super) fn run(
    conn: &Connection,
    path: &Path,
    fresh: bool,
    migrations: &[(i64, &str)],
) -> Result<(), String> {
    let tracked: bool = sql(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='schema_migrations')",
        [],
        |r| r.get(0),
    ))?;
    if !tracked {
        return Ok(());
    }
    let current = version(conn)?;
    if current < DESKTOP_SCHEMA || migrations.iter().all(|(v, _)| *v <= current) {
        return Ok(());
    }
    if !fresh {
        backup(conn, path, current)?;
    }
    for (next, statements) in migrations.iter().filter(|(v, _)| *v > current) {
        let tx = sql(Transaction::new_unchecked(
            conn,
            TransactionBehavior::Immediate,
        ))?;
        // Another process may have applied this version while we waited.
        if version(&tx)? < *next {
            sql(tx.execute_batch(statements))?;
            sql(tx.execute(
                "INSERT INTO schema_migrations(version,applied_at) VALUES(?1,?2)",
                params![next, now_millis()],
            ))?;
        }
        sql(tx.commit())?;
    }
    Ok(())
}

fn version(conn: &Connection) -> Result<i64, String> {
    sql(conn.query_row(
        "SELECT COALESCE(MAX(version),0) FROM schema_migrations",
        [],
        |r| r.get(0),
    ))
}

fn backup_path(path: &Path, version: i64) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!("{name}.v{version}.bak"))
}

fn backup(conn: &Connection, path: &Path, version: i64) -> Result<(), String> {
    let target = backup_path(path, version);
    if target.exists() {
        return Ok(());
    }
    // Unique per attempt: several processes may open the database at once.
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let partial = target.with_file_name(format!(
        "{}.{}-{:?}-{stamp}.partial",
        target.file_name().unwrap_or_default().to_string_lossy(),
        std::process::id(),
        std::thread::current().id()
    ));
    let destination = partial
        .to_str()
        .ok_or_else(|| format!("{} is not valid UTF-8", partial.display()))?;
    sql(conn.execute("VACUUM INTO ?1", [destination]))?;
    // VACUUM INTO does not fsync; a renamed but unsynced copy could be torn.
    // Windows flushes only through a writable handle.
    let copied = std::fs::OpenOptions::new()
        .write(true)
        .open(&partial)
        .and_then(|file| file.sync_all())
        .and_then(|()| {
            if target.exists() {
                std::fs::remove_file(&partial)
            } else {
                std::fs::rename(&partial, &target)
            }
        });
    if let Err(error) = copied {
        let _ = std::fs::remove_file(&partial);
        return Err(error.to_string());
    }
    #[cfg(unix)]
    if let Some(parent) = target.parent() {
        std::fs::File::open(parent)
            .and_then(|dir| dir.sync_all())
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{desktop_preferences::DesktopPreferences, store::Store};

    const ADD_COLUMN: &[(i64, &str)] = &[(20, "ALTER TABLE sessions ADD COLUMN native_note TEXT")];

    fn columns(conn: &Connection) -> Vec<String> {
        let mut query = conn.prepare("PRAGMA table_info(sessions)").unwrap();
        query
            .query_map([], |r| r.get(1))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    fn sessions(conn: &Connection) -> i64 {
        conn.query_row("SELECT COUNT(*) FROM sessions", [], |r| r.get(0))
            .unwrap()
    }

    fn open(path: &Path, read_only: bool) -> Result<Store, String> {
        Store::open_desktop_with_for_test(path, read_only, &DesktopPreferences::default, ADD_COLUMN)
    }

    #[test]
    fn migrations_ascend_past_the_final_desktop_schema() {
        let mut previous = DESKTOP_SCHEMA;
        for (version, _) in MIGRATIONS {
            assert!(*version > previous, "migration {version} is out of order");
            previous = *version;
        }
    }

    #[test]
    fn opening_an_existing_database_backs_it_up_before_the_first_native_migration() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("molfar.db");
        let store = Store::open_desktop(&path).unwrap();
        store.create("codex", "/project").unwrap();
        drop(store);
        drop(open(&path, false).unwrap());
        let conn = Connection::open(&path).unwrap();
        assert!(columns(&conn).contains(&"native_note".into()));
        assert_eq!(version(&conn).unwrap(), 20);
        let backup = Connection::open(backup_path(&path, 19)).unwrap();
        assert_eq!(version(&backup).unwrap(), 19);
        assert!(!columns(&backup).contains(&"native_note".into()));
        assert_eq!(sessions(&backup), 1);
        let saved = std::fs::read(backup_path(&path, 19)).unwrap();
        drop(open(&path, false).unwrap());
        assert_eq!(std::fs::read(backup_path(&path, 19)).unwrap(), saved);
        assert!(std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .all(|entry| !entry.file_name().to_string_lossy().ends_with(".partial")));
    }

    #[test]
    fn read_only_and_new_databases_take_no_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("molfar.db");
        drop(Store::open_desktop(&path).unwrap());
        drop(open(&path, true).unwrap());
        assert_eq!(version(&Connection::open(&path).unwrap()).unwrap(), 19);
        assert!(!backup_path(&path, 19).exists());
        let fresh = dir.path().join("fresh.db");
        drop(open(&fresh, false).unwrap());
        assert_eq!(version(&Connection::open(&fresh).unwrap()).unwrap(), 20);
        assert!(!backup_path(&fresh, 19).exists());
    }

    #[test]
    fn databases_without_the_final_desktop_schema_are_left_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("molfar.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(crate::store::legacy_schema::DESKTOP_V1)
            .unwrap();
        run(&conn, &path, false, ADD_COLUMN).unwrap();
        conn.execute_batch(
            "CREATE TABLE schema_migrations(version INTEGER PRIMARY KEY, applied_at INTEGER NOT NULL);
             INSERT INTO schema_migrations VALUES(18,0);",
        )
        .unwrap();
        run(&conn, &path, false, ADD_COLUMN).unwrap();
        assert!(!columns(&conn).contains(&"native_note".into()));
        assert!(!backup_path(&path, 18).exists());
    }

    #[test]
    fn concurrent_first_opens_share_one_backup_and_apply_each_migration_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("molfar.db");
        let store = Store::open_desktop(&path).unwrap();
        store.create("codex", "/project").unwrap();
        drop(store);
        let threads: Vec<_> = (0..4)
            .map(|_| {
                let path = path.clone();
                std::thread::spawn(move || open(&path, false).map(drop))
            })
            .collect();
        for thread in threads {
            thread.join().unwrap().unwrap();
        }
        let conn = Connection::open(&path).unwrap();
        let applied: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM schema_migrations WHERE version=20",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(applied, 1);
        assert_eq!(
            sessions(&Connection::open(backup_path(&path, 19)).unwrap()),
            1
        );
    }
}
