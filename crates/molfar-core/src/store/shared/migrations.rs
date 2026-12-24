//! Versions continue the desktop app's `schema_migrations` numbering.
use super::sql;
use rusqlite::{params, Connection, OpenFlags, Transaction, TransactionBehavior};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const DESKTOP_SCHEMA: i64 = 20;

/// Files older than this were never fully migrated by the desktop app and stay
/// exactly as they are. MOLFAR 2.0.0 also stamped its new databases with it.
const OLDEST_EXTENDABLE_SCHEMA: i64 = 19;

/// The lock holder copies the whole database before it migrates.
const LOCK_WAIT: Duration = Duration::from_secs(60);

/// Statements run inside a transaction, where SQLite ignores
/// `PRAGMA foreign_keys`: dropping a parent table deletes its child rows.
pub(super) const MIGRATIONS: &[(i64, &str)] = &[];

const _: () = assert!(
    numbered(MIGRATIONS),
    "native migrations start above the final desktop schema and ascend"
);

const fn numbered(migrations: &[(i64, &str)]) -> bool {
    let mut previous = DESKTOP_SCHEMA;
    let mut index = 0;
    while index < migrations.len() {
        if migrations[index].0 <= previous {
            return false;
        }
        previous = migrations[index].0;
        index += 1;
    }
    true
}

pub(super) fn run(
    conn: &Connection,
    path: &Path,
    fresh: bool,
    migrations: &[(i64, &str)],
) -> Result<(), String> {
    if pending_from(conn, migrations)?.is_none() {
        return Ok(());
    }

    sql(conn.busy_timeout(LOCK_WAIT))?;
    let migrated = migrate(conn, path, fresh, migrations);
    sql(conn.busy_timeout(super::BUSY_TIMEOUT))?;
    migrated
}

/// The write lock spans the backup and every step, so the backup is exactly
/// the state being migrated and a failure leaves the old version in place.
fn migrate(
    conn: &Connection,
    path: &Path,
    fresh: bool,
    migrations: &[(i64, &str)],
) -> Result<(), String> {
    let tx = sql(Transaction::new_unchecked(
        conn,
        TransactionBehavior::Immediate,
    ))?;
    // Another process may have migrated while we waited for the lock.
    let Some(current) = pending_from(&tx, migrations)? else {
        return Ok(());
    };

    if !fresh {
        backup(path, current)
            .map_err(|error| format!("Could not back up {}: {error}", path.display()))?;
    }

    if current < DESKTOP_SCHEMA {
        sql(complete_desktop_schema(&tx))?;
        record(&tx, DESKTOP_SCHEMA)?;
    }
    for (version, statements) in migrations.iter().filter(|(v, _)| *v > current) {
        sql(tx.execute_batch(statements))?;
        record(&tx, *version)?;
    }

    sql(tx.commit())
}

fn pending_from(conn: &Connection, migrations: &[(i64, &str)]) -> Result<Option<i64>, String> {
    let tracked: bool = sql(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='schema_migrations')",
        [],
        |r| r.get(0),
    ))?;
    if !tracked {
        return Ok(None);
    }

    let current = version(conn)?;
    let pending =
        current >= OLDEST_EXTENDABLE_SCHEMA && migrations.iter().any(|(v, _)| *v > current);
    Ok(pending.then_some(current))
}

fn version(conn: &Connection) -> Result<i64, String> {
    sql(conn.query_row(
        "SELECT COALESCE(MAX(version),0) FROM schema_migrations",
        [],
        |r| r.get(0),
    ))
}

fn record(conn: &Connection, version: i64) -> Result<(), String> {
    let now = since_epoch().map_err(|e| e.to_string())?.as_millis() as i64;
    sql(conn.execute(
        "INSERT INTO schema_migrations(version,applied_at) VALUES(?1,?2)",
        params![version, now],
    ))?;
    Ok(())
}

/// The desktop app's own step from 19 to 20, plus the board tables it created
/// at startup. Databases created by MOLFAR 2.0.0 already have the column.
fn complete_desktop_schema(conn: &Connection) -> rusqlite::Result<()> {
    let has_card: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('sessions') WHERE name='task_card_id')",
        [],
        |r| r.get(0),
    )?;
    if !has_card {
        conn.execute_batch("ALTER TABLE sessions ADD COLUMN task_card_id TEXT")?;
    }

    conn.execute_batch(
        "DROP INDEX IF EXISTS sessions_cwd_cover_idx;
         CREATE INDEX sessions_cwd_cover_idx
           ON sessions (cwd, has_user_message, updated_at DESC, id, harness,
                        model, runtime_mode, title, provider_session_id,
                        created_at, branch, archived, pinned,
                        linked_work_item_json, worktree_cwd, worktree_removed,
                        is_draft, automation_id, sidebar_hidden, task_card_id);",
    )?;
    crate::task_board::schema::ensure_tables(conn)
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    path.with_file_name(name)
}

/// Only call while holding the write lock: it makes the partial path ours.
fn backup(path: &Path, version: i64) -> Result<(), String> {
    let partial = sibling(path, ".backup.partial");
    let stamp = since_epoch().map_err(|e| e.to_string())?.as_nanos();
    let target = sibling(path, &format!(".v{version}-{stamp}.bak"));

    remove_leftover(&partial).map_err(|e| e.to_string())?;
    let written = copy_database(path, &partial)
        .and_then(|()| publish(&partial, &target).map_err(|e| e.to_string()));
    if written.is_err() {
        let _ = fs::remove_file(&partial);
    }
    written
}

fn remove_leftover(partial: &Path) -> io::Result<()> {
    match fs::remove_file(partial) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// `VACUUM INTO` is refused inside the caller's transaction, so it needs its
/// own connection, closed on return: an open reader can block the commit.
fn copy_database(path: &Path, partial: &Path) -> Result<(), String> {
    let destination = partial
        .to_str()
        .ok_or_else(|| format!("{} is not valid UTF-8", partial.display()))?;
    let source = sql(Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    ))?;
    sql(source.execute("VACUUM INTO ?1", [destination]))?;
    source.close().map_err(|(_, error)| error.to_string())
}

fn publish(partial: &Path, target: &Path) -> io::Result<()> {
    // VACUUM INTO does not fsync; a renamed but unsynced copy could be torn.
    // Windows flushes only through a writable handle.
    fs::OpenOptions::new()
        .write(true)
        .open(partial)?
        .sync_all()?;
    if target.exists() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    fs::rename(partial, target)?;

    #[cfg(unix)]
    fs::File::open(directory_of(target))?.sync_all()?;
    Ok(())
}

/// A bare file name has the parent `""`, which cannot be opened.
#[cfg(unix)]
fn directory_of(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

fn since_epoch() -> Result<Duration, std::time::SystemTimeError> {
    SystemTime::now().duration_since(UNIX_EPOCH)
}

#[cfg(test)]
mod tests;
