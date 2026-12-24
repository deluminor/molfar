use super::*;
use crate::{
    desktop_preferences::DesktopPreferences,
    store::{legacy_schema, Store},
};

const ADD_NOTE: &[(i64, &str)] = &[(21, "ALTER TABLE sessions ADD COLUMN native_note TEXT")];
const SECOND_STEP_FAILS: &[(i64, &str)] = &[
    (21, "ALTER TABLE sessions ADD COLUMN native_note TEXT"),
    (
        22,
        "UPDATE sessions SET title='lost'; INSERT INTO missing VALUES(1);",
    ),
];

fn open(path: &Path, read_only: bool, migrations: &[(i64, &'static str)]) -> Result<Store, String> {
    Store::open_desktop_with_for_test(path, read_only, &DesktopPreferences::default, migrations)
}

fn database(schema: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("molfar.db");
    Connection::open(&path)
        .unwrap()
        .execute_batch(schema)
        .unwrap();
    (dir, path)
}

fn native_database() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("molfar.db");
    let store = Store::open_desktop(&path).unwrap();
    store.create("codex", "/project").unwrap();
    (dir, path)
}

fn backups(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "bak"))
        .collect();
    found.sort();
    found
}

fn schema(path: &Path) -> Vec<String> {
    let conn = Connection::open(path).unwrap();
    let mut query = conn
        .prepare("SELECT name || ': ' || COALESCE(sql,'') FROM sqlite_master ORDER BY name")
        .unwrap();
    query
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

fn row_counts(path: &Path) -> Vec<(String, i64)> {
    let conn = Connection::open(path).unwrap();
    let mut query = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name!='schema_migrations' ORDER BY name")
        .unwrap();
    let tables: Vec<String> = query
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    tables
        .into_iter()
        .map(|table| {
            let count = conn
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
                .unwrap();
            (table, count)
        })
        .collect()
}

fn titles(path: &Path) -> Vec<String> {
    let conn = Connection::open(path).unwrap();
    let mut query = conn
        .prepare("SELECT title FROM sessions ORDER BY id")
        .unwrap();
    query
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

fn has(path: &Path, column: &str) -> bool {
    let conn = Connection::open(path).unwrap();
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('sessions') WHERE name=?1)",
        [column],
        |r| r.get(0),
    )
    .unwrap()
}

fn version_of(path: &Path) -> i64 {
    version(&Connection::open(path).unwrap()).unwrap()
}

fn assert_no_partial(path: &Path) {
    assert!(!sibling(path, ".backup.partial").exists());
}

#[test]
fn native_migrations_must_ascend_past_the_final_desktop_schema() {
    assert!(numbered(&[]));
    assert!(numbered(&[(21, ""), (22, ""), (30, "")]));
    for rejected in [
        &[(19, "")][..],
        &[(20, "")],
        &[(20, ""), (21, "")],
        &[(21, ""), (21, "")],
        &[(22, ""), (21, "")],
    ] {
        assert!(!numbered(rejected), "{rejected:?}");
    }
}

#[test]
fn final_desktop_database_is_backed_up_then_migrated_once() {
    let (dir, path) = database(legacy_schema::DESKTOP_V1_0_23);
    let (schema_before, rows_before) = (schema(&path), row_counts(&path));

    let store = open(&path, false, ADD_NOTE).unwrap();
    assert_eq!(store.sessions().unwrap().len(), 3);
    assert_eq!(store.list_notes().unwrap().len(), 2);
    let board = store.board_snapshot(None, false, None).unwrap();
    assert_eq!(board.cards.len(), 2);
    drop(store);

    assert_eq!(version_of(&path), 21);
    assert!(has(&path, "native_note"));
    assert_eq!(row_counts(&path), rows_before);
    let copies = backups(dir.path());
    assert_eq!(copies.len(), 1);
    assert_eq!(schema(&copies[0]), schema_before);
    assert_eq!(row_counts(&copies[0]), rows_before);
    assert_eq!(version_of(&copies[0]), 20);

    drop(open(&path, false, ADD_NOTE).unwrap());
    assert_eq!(backups(dir.path()), copies);
    assert_eq!(version_of(&path), 21);
    assert_no_partial(&path);
}

#[test]
fn databases_at_19_are_completed_to_the_final_desktop_schema_first() {
    let (desktop_dir, desktop) = database(legacy_schema::DESKTOP_V1_0_23);
    Connection::open(&desktop)
        .unwrap()
        .execute_batch(
            "DROP INDEX sessions_cwd_cover_idx;
             ALTER TABLE sessions DROP COLUMN task_card_id;
             DROP TABLE task_board_artifacts;
             DROP TABLE task_board_stage_runs;
             DROP TABLE task_board_cards;
             DROP TABLE task_board_settings;
             DELETE FROM schema_migrations WHERE version=20;",
        )
        .unwrap();
    let (native_dir, native) = native_database();

    for (dir, path) in [(&desktop_dir, &desktop), (&native_dir, &native)] {
        let (schema_before, titles_before) = (schema(path), titles(path));
        assert_eq!(version_of(path), 19);

        let store = open(path, false, ADD_NOTE).unwrap();
        store.board_snapshot(None, false, None).unwrap();
        drop(store);

        assert_eq!(version_of(path), 21);
        assert!(has(path, "task_card_id") && has(path, "native_note"));
        assert!(schema(path)
            .iter()
            .any(|entry| entry.starts_with("sessions_cwd_cover_idx")
                && entry.contains("task_card_id")));
        assert_eq!(titles(path), titles_before);
        let copies = backups(dir.path());
        assert_eq!(copies.len(), 1);
        assert_eq!(version_of(&copies[0]), 19);
        assert_eq!(schema(&copies[0]), schema_before);
        assert_eq!(titles(&copies[0]), titles_before);
    }
}

#[test]
fn opening_without_pending_migrations_changes_nothing() {
    let (dir, path) = database(legacy_schema::DESKTOP_V1_0_23);
    let before = fs::read(&path).unwrap();
    drop(Store::open_desktop(&path).unwrap());
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(backups(dir.path()).is_empty());
}

#[test]
fn a_failed_backup_aborts_before_any_change() {
    let (dir, path) = database(legacy_schema::DESKTOP_V1_0_23);
    let before = fs::read(&path).unwrap();
    fs::create_dir(sibling(&path, ".backup.partial")).unwrap();

    let error = open(&path, false, ADD_NOTE).err().unwrap();

    assert!(error.contains("Could not back up"), "{error}");
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(backups(dir.path()).is_empty());
}

#[test]
fn a_retry_after_a_failed_migration_backs_up_the_current_data() {
    let (dir, path) = database(legacy_schema::DESKTOP_V1_0_23);
    let schema_before = schema(&path);

    assert!(open(&path, false, SECOND_STEP_FAILS).is_err());
    assert_eq!(version_of(&path), 20);
    assert_eq!(schema(&path), schema_before);
    assert_eq!(titles(&path), ["Alpha", "Beta", "Gamma"]);
    let first = backups(dir.path());
    assert_eq!(first.len(), 1);
    let first_bytes = fs::read(&first[0]).unwrap();

    Connection::open(&path)
        .unwrap()
        .execute("UPDATE sessions SET title='Renamed' WHERE id='s3'", [])
        .unwrap();
    drop(open(&path, false, ADD_NOTE).unwrap());

    assert_eq!(version_of(&path), 21);
    let copies = backups(dir.path());
    assert_eq!(copies.len(), 2);
    assert_eq!(copies[0], first[0]);
    assert_eq!(fs::read(&copies[0]).unwrap(), first_bytes);
    assert_eq!(titles(&copies[1]), ["Alpha", "Beta", "Renamed"]);
    assert_eq!(version_of(&copies[1]), 20);
}

#[test]
fn the_usual_lock_wait_returns_after_a_failed_or_finished_migration() {
    let (_dir, path) = database(legacy_schema::DESKTOP_V1_0_23);
    let conn = Connection::open(&path).unwrap();
    let wait = || -> i64 {
        conn.query_row("PRAGMA busy_timeout", [], |r| r.get(0))
            .unwrap()
    };
    let usual = crate::store::shared::BUSY_TIMEOUT.as_millis() as i64;

    assert!(run(&conn, &path, false, SECOND_STEP_FAILS).is_err());
    assert_eq!(wait(), usual);
    conn.busy_timeout(Duration::ZERO).unwrap();
    run(&conn, &path, false, ADD_NOTE).unwrap();
    assert_eq!(wait(), usual);
}

#[cfg(unix)]
#[test]
fn a_bare_database_name_syncs_the_current_directory() {
    assert_eq!(directory_of(Path::new("molfar.db")), Path::new("."));
    assert_eq!(
        directory_of(Path::new("/data/molfar.db")),
        Path::new("/data")
    );
}

#[test]
fn a_partial_backup_left_by_a_crash_is_replaced() {
    let (dir, path) = database(legacy_schema::DESKTOP_V1_0_23);
    fs::write(sibling(&path, ".backup.partial"), "torn").unwrap();
    drop(open(&path, false, ADD_NOTE).unwrap());
    let copies = backups(dir.path());
    assert_eq!(copies.len(), 1);
    assert_eq!(titles(&copies[0]).len(), 3);
    assert_no_partial(&path);
}

#[test]
fn the_backup_includes_a_write_that_was_committing_when_the_migration_started() {
    for journal in ["WAL", "DELETE"] {
        let (dir, path) = database(legacy_schema::DESKTOP_V1_0_23);
        let writer = Connection::open(&path).unwrap();
        writer
            .execute_batch(&format!(
                "PRAGMA journal_mode={journal};
                 BEGIN IMMEDIATE;
                 UPDATE sessions SET title='Late' WHERE id='s1';"
            ))
            .unwrap();

        let migrating = std::thread::spawn({
            let path = path.clone();
            move || open(&path, false, ADD_NOTE).map(drop)
        });
        std::thread::sleep(Duration::from_millis(300));
        assert!(backups(dir.path()).is_empty());
        writer.execute_batch("COMMIT").unwrap();
        migrating.join().unwrap().unwrap();

        let copies = backups(dir.path());
        assert_eq!(copies.len(), 1);
        assert_eq!(titles(&copies[0]), ["Late", "Beta", "Gamma"]);
        assert_eq!(version_of(&path), 21);
    }
}

#[test]
fn read_only_and_new_databases_take_no_backup() {
    let (dir, path) = native_database();
    drop(open(&path, true, ADD_NOTE).unwrap());
    assert_eq!(version_of(&path), 19);
    assert!(backups(dir.path()).is_empty());

    let fresh = dir.path().join("fresh.db");
    drop(open(&fresh, false, ADD_NOTE).unwrap());
    assert_eq!(version_of(&fresh), 21);
    assert!(backups(dir.path()).is_empty());
}

#[test]
fn databases_older_than_the_extendable_schema_are_left_untouched() {
    let (dir, path) = database(legacy_schema::DESKTOP_V1);
    let conn = Connection::open(&path).unwrap();
    run(&conn, &path, false, ADD_NOTE).unwrap();
    conn.execute_batch(
        "CREATE TABLE schema_migrations(version INTEGER PRIMARY KEY, applied_at INTEGER NOT NULL);
         INSERT INTO schema_migrations VALUES(18,0);",
    )
    .unwrap();
    run(&conn, &path, false, ADD_NOTE).unwrap();
    assert!(!has(&path, "native_note"));
    assert!(backups(dir.path()).is_empty());
}

#[test]
fn concurrent_first_opens_share_one_backup_and_apply_each_migration_once() {
    let (dir, path) = native_database();
    let threads: Vec<_> = (0..4)
        .map(|_| {
            let path = path.clone();
            std::thread::spawn(move || open(&path, false, ADD_NOTE).map(drop))
        })
        .collect();
    for thread in threads {
        thread.join().unwrap().unwrap();
    }
    assert_eq!(version_of(&path), 21);
    let copies = backups(dir.path());
    assert_eq!(copies.len(), 1);
    assert_eq!(version_of(&copies[0]), 19);
    assert_eq!(titles(&copies[0]).len(), 1);
}
