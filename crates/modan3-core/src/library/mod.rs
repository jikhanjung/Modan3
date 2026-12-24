//! A library: one folder holding the database and the attached files (devlog P02).
//!
//! ```text
//! <library>/Modan3.db
//! <library>/files/<specimen uuid>/<kind>-<token>.<extension>
//! <library>/backups/
//! ```
//!
//! Every method that changes something does it completely or not at all, and
//! [`Library::change`] makes one such step of several.

mod analysis;
mod attachment;
mod dataset;
mod import_warning;
mod modan2;
mod specimen;

use std::fs;
use std::ops::Deref;
use std::path::{Path, PathBuf};

use rusqlite::config::DbConfig;
use rusqlite::types::{Assign, FromSql, FromSqlResult, ToSql, ValueRef};
use rusqlite::{Connection, ErrorCode, OpenFlags, TransactionBehavior};

use crate::error::{Error, Result};
use crate::identity::APP_NAME;

pub use analysis::{Analysis, AnalysisSummary, NewAnalysis, Source, StoredSource};
pub use attachment::{Attachment, AttachmentKind, NewImage};
pub use dataset::{CurveDef, Dataset, LandmarkDef, Variable};
pub use import_warning::{Dangling, ImportProblem, ImportWarning};
pub use modan2::ImportReport;
pub use specimen::{LandmarkValue, Overview, Specimen, Trace};

/// "MDN3" in the file header, so that other SQLite files are told apart.
const APPLICATION_ID: i32 = 0x4D44_4E33;

/// Entry `i` takes a database from schema version `i` to `i + 1`.
const MIGRATIONS: &[&str] = &[include_str!("schema.sql")];

/// The current time, in the format of every time in the database.
const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%fZ', 'now')";

/// SQL for a random (version 4) UUID, the same as the default in the schema.
const NEW_UUID: &str = "(lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', (random() & 3) + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6))))";

macro_rules! ids {
    ($($(#[$doc:meta])* $name:ident),* $(,)?) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub i64);

        impl ToSql for $name {
            fn to_sql(&self, a: Assign<'_>) -> rusqlite::Result<()> {
                self.0.to_sql(a)
            }
        }

        impl FromSql for $name {
            fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
                i64::column_result(value).map(Self)
            }
        }
    )*};
}

ids! {
    DatasetId,
    /// A landmark definition of a dataset.
    LandmarkId,
    /// A curve definition of a dataset.
    CurveId,
    VariableId,
    SpecimenId,
    AnalysisId,
}

pub struct Library {
    root: PathBuf,
    db: Connection,
    /// How many steps are open, one inside the other.
    depth: usize,
    /// Files written since the outermost step began; removed if it fails.
    made: Vec<PathBuf>,
    /// Files and folders that nothing refers to any more once that step succeeds.
    dropped: Vec<PathBuf>,
}

impl Library {
    /// Makes a new, empty library in `root`, which may exist already.
    pub fn create(root: &Path) -> Result<Self> {
        fs::create_dir_all(root).map_err(Error::io(root))?;
        let mut db = connect(&database_path(root), OpenFlags::SQLITE_OPEN_CREATE)?;
        // Not by the size of the file: opening it has just undone a creation that was
        // interrupted.
        let empty = !db.prepare("SELECT 1 FROM sqlite_schema")?.exists([])?
            && pragma(&db, "application_id")? == 0
            && pragma(&db, "user_version")? == 0;
        if !empty {
            return Err(Error::invalid(format!(
                "there is already a library in {}",
                root.display()
            )));
        }
        migrate(&mut db, MIGRATIONS)?;
        Self::with(root, db)
    }

    /// Opens an existing library. A missing one is an error, never an empty new one:
    /// its drive may just not be connected.
    pub fn open(root: &Path) -> Result<Self> {
        let path = database_path(root);
        if !path.is_file() {
            return Err(Error::invalid(format!(
                "there is no library in {}",
                root.display()
            )));
        }
        let mut db = connect(&path, OpenFlags::empty())?;
        if pragma(&db, "application_id")? != i64::from(APPLICATION_ID) {
            return Err(Error::invalid(format!(
                "{} is not a {APP_NAME} library",
                path.display()
            )));
        }
        upgrade(&mut db, MIGRATIONS, &root.join("backups"))?;
        Self::with(root, db)
    }

    fn with(root: &Path, db: Connection) -> Result<Self> {
        // Not WAL: the library may be on a network drive or in a synchronised folder.
        db.query_row("PRAGMA journal_mode = DELETE", [], |_| Ok(()))?;
        Ok(Self {
            root: root.to_path_buf(),
            db,
            depth: 0,
            made: Vec::new(),
            dropped: Vec::new(),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Does everything in `steps` or, if it returns an error, nothing: for a dialog that
    /// is confirmed, the import of a file, an undo. It is also much faster than the same
    /// calls one by one, since each of those waits for the disk.
    ///
    /// Others can read meanwhile but not save, so attach large files outside of it. An id
    /// that `steps` was given means nothing if this returns an error.
    pub fn change<T>(&mut self, steps: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let step = self.begin()?;
        let value = steps(step.library)?;
        step.commit()?;
        Ok(value)
    }

    /// The outermost step waits for the write lock right away, so that what is read inside
    /// is still true when it is written.
    fn begin(&mut self) -> Result<Step<'_>> {
        self.lock()?;
        self.step()
    }

    /// The first half of `begin`, for the import, which waits longer.
    fn lock(&mut self) -> Result<()> {
        if self.depth == 0 {
            self.db.execute_batch("BEGIN IMMEDIATE")?;
        } else if self.db.is_autocommit() {
            // SQLite gives a transaction up by itself, for example when the disk is full.
            return Err(Error::Database(
                "an earlier step of this change has failed".into(),
            ));
        } else {
            self.db.execute_batch("SAVEPOINT step")?;
        }
        Ok(())
    }

    fn step(&mut self) -> Result<Step<'_>> {
        self.depth += 1;
        let step = Step {
            files: (self.made.len(), self.dropped.len()),
            done: false,
            library: self,
        };
        // A newer program may have upgraded the library while this one had it open.
        check_version(pragma(&step, "user_version")?, MIGRATIONS.len() as i64)?;
        Ok(step)
    }
}

/// An open transaction, or a part of one. It is undone unless it is committed.
struct Step<'a> {
    library: &'a mut Library,
    files: (usize, usize),
    done: bool,
}

impl Step<'_> {
    fn commit(mut self) -> Result<()> {
        let library = &mut *self.library;
        if library.depth > 1 {
            library.db.execute_batch("RELEASE step")?;
        } else {
            if let Err(e) = library.db.execute_batch("COMMIT") {
                if e.sqlite_error_code() == Some(ErrorCode::SystemIoFailure) {
                    // On a network drive it may have taken effect all the same. A file that
                    // nothing refers to does no harm, a missing one does.
                    library.made.clear();
                }
                return Err(e.into());
            }
            library.made.clear();
            // What cannot be deleted, for example because another program shows it, does no
            // harm: nothing refers to it. It is tried again after the next change.
            library.dropped.retain(|path| !remove(path));
        }
        self.done = true;
        Ok(())
    }
}

impl Drop for Step<'_> {
    fn drop(&mut self) {
        let library = &mut *self.library;
        if !self.done {
            let _ = library.db.execute_batch(if library.depth > 1 {
                "ROLLBACK TO step; RELEASE step"
            } else {
                "ROLLBACK"
            });
            for path in library.made.drain(self.files.0..) {
                remove(&path);
            }
            library.dropped.truncate(self.files.1);
        }
        library.depth -= 1;
    }
}

impl Deref for Step<'_> {
    type Target = Connection;

    fn deref(&self) -> &Connection {
        &self.library.db
    }
}

/// Deletes a file, or a folder with what is in it. True if it is gone.
fn remove(path: &Path) -> bool {
    let done = if path.is_dir() && !path.is_symlink() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    done.is_ok() || !path.exists()
}

fn database_path(root: &Path) -> PathBuf {
    root.join(format!("{APP_NAME}.db"))
}

fn connect(path: &Path, extra: OpenFlags) -> Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX | extra;
    let db = Connection::open_with_flags(path, flags)?;
    // EXTRA: files are deleted right after a commit, which must not be lost by then.
    // Without spilling, others can read until a large change is committed.
    db.execute_batch(
        "PRAGMA foreign_keys = ON; PRAGMA trusted_schema = OFF;
         PRAGMA synchronous = EXTRA; PRAGMA cache_spill = OFF;",
    )?;
    // The schema has none. In a library from someone else they could discard what is saved.
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_TRIGGER, false)?;
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_VIEW, false)?;
    Ok(db)
}

fn pragma(db: &Connection, name: &str) -> Result<i64> {
    Ok(db.pragma_query_value(None, name, |r| r.get(0))?)
}

fn check_version(version: i64, newest: i64) -> Result<()> {
    if version > newest {
        return Err(Error::invalid(format!(
            "this library was made by a newer {APP_NAME} (format {version}, this program knows {newest}); please update {APP_NAME}"
        )));
    }
    Ok(())
}

/// Brings an older database up to date after copying it to `backups`.
fn upgrade(db: &mut Connection, migrations: &[&str], backups: &Path) -> Result<()> {
    let version = pragma(db, "user_version")?;
    let newest = migrations.len() as i64;
    check_version(version, newest)?;
    if version == newest {
        return Ok(());
    }
    fs::create_dir_all(backups).map_err(Error::io(backups))?;
    // Two programs may upgrade at the same moment, and each may only delete its own copy.
    let stamp: String = db.query_row(
        "SELECT strftime('%Y%m%dT%H%M%SZ', 'now') || '-' || lower(hex(randomblob(4)))",
        [],
        |r| r.get(0),
    )?;
    let copy = backups.join(format!("{APP_NAME}-format{version}-{stamp}.db"));
    // Under its final name only when it is complete.
    let part = copy.with_extension("part");
    let Some(target) = part.to_str() else {
        return Err(Error::invalid(format!(
            "cannot back up to {}: the path is not valid Unicode",
            copy.display()
        )));
    };
    let done = db
        .execute("VACUUM INTO ?1", [target])
        .map_err(Error::from)
        .and_then(|_| fs::rename(&part, &copy).map_err(Error::io(&copy)))
        .and_then(|()| migrate(db, migrations));
    if done.is_err() {
        remove(&part);
        if pragma(db, "user_version")? == version {
            // The library is unchanged, and every start would add another copy.
            remove(&copy);
        }
    }
    done
}

/// Runs the missing migrations in one transaction.
fn migrate(db: &mut Connection, migrations: &[&str]) -> Result<()> {
    // Rebuilding a table must not cascade into the tables that refer to it. The
    // setting cannot be changed inside a transaction.
    db.pragma_update(None, "foreign_keys", false)?;
    let done = run_migrations(db, migrations);
    db.pragma_update(None, "foreign_keys", true)?;
    done
}

fn run_migrations(db: &mut Connection, migrations: &[&str]) -> Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let broken = || -> Result<i64> {
        let sql = "SELECT count(*) FROM pragma_foreign_key_check";
        Ok(tx.query_row(sql, [], |r| r.get(0))?)
    };
    // References that another tool has broken before must not block the upgrade.
    let broken_before = broken()?;
    // Read again under the lock: another program may have been faster.
    let version = usize::try_from(pragma(&tx, "user_version")?).unwrap_or(0);
    for sql in migrations.iter().skip(version) {
        tx.execute_batch(sql)?;
    }
    if broken()? > broken_before {
        return Err(Error::Database("a migration left broken references".into()));
    }
    tx.pragma_update(None, "application_id", APPLICATION_ID)?;
    tx.pragma_update(None, "user_version", version.max(migrations.len()) as i64)?;
    tx.commit()?;
    Ok(())
}

/// For updates and deletes by id.
fn expect_one(changed: usize, what: &str) -> Result<()> {
    if changed == 0 {
        return Err(Error::invalid(format!("the {what} no longer exists")));
    }
    Ok(())
}

/// The position after the last row of `owner` in a table with an order of its own.
fn next_position(db: &Connection, table: &str, owner: DatasetId) -> Result<i64> {
    let sql = format!("SELECT coalesce(max(position) + 1, 0) FROM {table} WHERE dataset_id = ?1");
    Ok(db.prepare_cached(&sql)?.query_row([owner], |r| r.get(0))?)
}

/// Puts the rows of `owner` into the order of `ids`, which must name each exactly once.
fn reorder(db: &Connection, table: &str, owner: DatasetId, ids: &[i64]) -> Result<()> {
    let mut current: Vec<i64> = db
        .prepare(&format!("SELECT id FROM {table} WHERE dataset_id = ?1"))?
        .query_map([owner], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut wanted = ids.to_vec();
    current.sort_unstable();
    wanted.sort_unstable();
    if current != wanted {
        return Err(Error::invalid(
            "the new order must contain every item exactly once",
        ));
    }
    let mut update = db.prepare(&format!("UPDATE {table} SET position = ?1 WHERE id = ?2"))?;
    for (position, id) in ids.iter().enumerate() {
        update.execute((position as i64, id))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
