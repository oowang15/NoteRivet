use crate::record::{Memory, Note};
use crate::{Failure, Result};
use rusqlite::{Connection, TransactionBehavior, params};
use std::{
    fs::OpenOptions,
    path::Path,
    time::{Duration, Instant},
};

const APP: i64 = 0x4D45_4D31;
const LEGACY: i64 = 0x4D45_4D30;

// SQLite's stock five-second handler eventually polls every 100 ms. A writer
// doing back-to-back durable commits can reacquire the file between every poll.
// Vary the interval from 0.5 to 1.5 ms within the same wall-clock budget.
// This waits for the lock inside SQLite; it never replays a transaction.
pub(crate) fn writer_wait(db: &mut Connection) -> rusqlite::Result<()> {
    let mut started = Instant::now();
    db.busy_handler(Some(move |attempt: i32| {
        if attempt == 0 {
            started = Instant::now();
        }
        let remaining = Duration::from_secs(5).saturating_sub(started.elapsed());
        if remaining.is_zero() {
            return false;
        }
        let delay = Duration::from_micros(500 + 10 * u64::from(attempt.unsigned_abs() % 101));
        std::thread::sleep(delay.min(remaining));
        true
    }))
}

pub(crate) fn open(path: &Path, legacy: bool) -> Result<Connection> {
    let mut opts = OpenOptions::new();
    opts.read(true).write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    match opts.open(path) {
        Ok(_) => (),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let metadata = path.symlink_metadata().map_err(|_| Failure::Internal)?;
            if !metadata.is_file() {
                return Err(Failure::Invalid("database must be a regular file"));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if metadata.permissions().mode() & 0o077 != 0 && !legacy {
                    return Err(Failure::Invalid(
                        "private database requires owner-only permissions",
                    ));
                }
            }
        }
        Err(_) => return Err(Failure::Internal),
    }
    let mut db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    writer_wait(&mut db)?;
    db.execute_batch(
        "PRAGMA secure_delete=ON; PRAGMA temp_store=MEMORY; PRAGMA trusted_schema=OFF;",
    )?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let app: i64 = tx.query_row("PRAGMA application_id", [], |r| r.get(0))?;
    let version: i64 = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let mode: String = tx.query_row("PRAGMA journal_mode", [], |r| r.get(0))?;
    let expected = if legacy { LEGACY } else { APP };
    if mode != "delete" {
        return Err(Failure::Invalid("requires rollback DELETE journal mode"));
    }
    if (app, version) == (0, 0) {
        let tables: i64 = tx.query_row("SELECT count(*) FROM sqlite_schema", [], |r| r.get(0))?;
        if tables != 0 {
            return Err(Failure::Invalid("unversioned database: use a fresh path"));
        }
        let schema = if legacy {
            "CREATE TABLE memories(id INTEGER PRIMARY KEY AUTOINCREMENT, text TEXT NOT NULL,
             created_at TEXT NOT NULL DEFAULT '')"
        } else {
            "CREATE TABLE memories(id INTEGER PRIMARY KEY AUTOINCREMENT, record TEXT NOT NULL,
             vector BLOB CHECK(vector IS NULL OR length(vector)=4096),
             active INTEGER NOT NULL DEFAULT 1 CHECK(active IN (0,1))) STRICT"
        };
        tx.execute_batch(schema)?;
        tx.pragma_update(None, "application_id", expected)?;
        tx.pragma_update(None, "user_version", 1)?;
    } else if (app, version) != (expected, 1) {
        return Err(Failure::Invalid(
            "wrong database mode or unsupported schema version",
        ));
    }
    tx.commit()?;
    Ok(db)
}

pub(crate) fn save(db: &mut Connection, note: &Note, vector: Option<&[f32]>) -> Result<i64> {
    let record = serde_json::to_string(note).map_err(|_| Failure::Internal)?;
    let packed = vector.map(|v| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>());
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(id) = note.supersedes {
        let n = tx.execute(
            "UPDATE memories SET active=0 WHERE id=? AND active=1
             AND json_extract(record,'$.subject')=? AND json_extract(record,'$.source.when')<=?",
            params![id, note.subject, note.source.when],
        )?;
        if n != 1 {
            return Err(Failure::Invalid(
                "missing, newer, retired or unrelated predecessor",
            ));
        }
    }
    tx.execute(
        "INSERT INTO memories(record,vector) VALUES(?,?)",
        params![record, packed],
    )?;
    let id = tx.last_insert_rowid();
    tx.commit()?;
    Ok(id)
}

pub(crate) fn forget(db: &mut Connection, id: i64) -> Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if tx.execute("DELETE FROM memories WHERE id=?", [id])? != 1 {
        return Err(Failure::Invalid("unknown id"));
    }
    tx.commit()?;
    // Post-commit search by immutable, never-reused identity, not by non-unique text.
    let found: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM memories WHERE id=?)",
        [id],
        |r| r.get(0),
    )?;
    if found {
        return Err(Failure::Internal);
    }
    Ok(())
}

pub(crate) fn revision(db: &Connection) -> Result<i64> {
    Ok(db.query_row("PRAGMA data_version", [], |row| row.get(0))?)
}

pub(crate) fn visit(db: &Connection, mut accept: impl FnMut(Memory)) -> Result<()> {
    let mut stmt = db.prepare("SELECT id,record,vector FROM memories WHERE active=1")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let record: String = row.get(1)?;
        let note: Note = serde_json::from_str(&record).map_err(|_| Failure::Internal)?;
        accept(Memory {
            id: row.get(0)?,
            note,
            vector: row.get(2)?,
        });
    }
    Ok(())
}
