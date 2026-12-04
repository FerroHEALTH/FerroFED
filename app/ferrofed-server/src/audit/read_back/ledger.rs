// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The read-back ledger: what the gateway delivered of each access record,
//! over `redb`, in the file `ledger_file` names or in memory.
//!
//! Each entry is keyed by when the record was recorded and the gateway's id
//! of its request, and holds the record's period and security labels
//! (`Mark`); it holds no patient, no caller and no other part of the
//! record. An entry is dropped once every record under its key has passed
//! the first date it may be deleted on, so the ledger never outlives what it
//! checks. The faults the read-back found are kept beside the entries until
//! a later read-back finds the record whole again, and two cursors say how
//! far the read-back has come. `redb` is an ACID embedded store
//! (<https://docs.rs/redb/5.0.1/redb/>). No specification governs the
//! ledger: our own design.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use ferrofed_identity::ihe::audit::balp::{Kept, Noted};
use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition, WriteTransaction};

use super::record::{Mark, Written};
use crate::stored::embedded::open_prepared;

/// The layout this binary writes, under the key [`LAYOUT`].
const VERSION: u32 = 1;

/// The key the layout version is kept under.
const LAYOUT: &str = "audit_read_back";

/// The entries: (recorded, in microseconds since the Unix epoch; request id)
/// to the marks of the records under that key, as JSON.
const WRITTEN: TableDefinition<'static, (i64, &str), &str> =
    TableDefinition::new("read_back_written");

/// The entries a read-back found not whole, under the same key, to the
/// fault's class.
const FAULTED: TableDefinition<'static, (i64, &str), &str> =
    TableDefinition::new("read_back_faulted");

/// How far the read-back has come, by cursor name, in microseconds.
const CURSORS: TableDefinition<'static, &str, i64> = TableDefinition::new("read_back_cursors");

/// The most records noted and not yet written to the ledger; one past it is
/// counted and left unchecked.
// NOTE: no specification governs this: our own design; the buffer is written every second,
// so this holds a burst of a hundred thousand accesses between two writes.
const BUFFERED: usize = 100_000;

/// The key of an entry: when its record was recorded, in microseconds since
/// the Unix epoch, and the gateway's id of its request.
pub(crate) type Key = (i64, String);

/// Why the ledger could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum LedgerError {
    /// The ledger file cannot be opened, read or written.
    #[error("the audit read-back ledger cannot be used")]
    Backend(#[source] Box<dyn std::error::Error + Send + Sync>),
    /// The ledger file was written by a newer FerroFED.
    #[error(
        "the audit read-back ledger has layout {found}, and this gateway knows up to {VERSION}"
    )]
    Newer {
        /// The layout the file records.
        found: u32,
    },
}

impl LedgerError {
    /// `error` as a backend failure.
    fn backend(error: impl Into<redb::Error>) -> Self {
        Self::Backend(Box::new(error.into()))
    }
}

/// The ledger, with the records noted and not yet written to it.
pub struct Ledger {
    database: Database,
    buffered: Mutex<Vec<Written>>,
    unnoted: AtomicU64,
}

impl std::fmt::Debug for Ledger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ledger")
            .field("unnoted", &self.unnoted.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

impl Ledger {
    /// Opens the ledger at `path`, creating it when absent, or in memory
    /// without one.
    ///
    /// # Errors
    ///
    /// [`LedgerError::Backend`] for a file that cannot be opened or created,
    /// or is held by another process, and [`LedgerError::Newer`] for a file
    /// of a newer layout, which is left as it was.
    pub fn open(path: Option<&Path>) -> Result<Self, LedgerError> {
        let database = if let Some(path) = path {
            if let Some(directory) = path.parent().filter(|it| !it.as_os_str().is_empty()) {
                directory_builder()
                    .create(directory)
                    .map_err(|error| LedgerError::Backend(Box::new(error)))?;
            }
            open_prepared(path, LAYOUT, prepare, LedgerError::backend)?
        } else {
            let database = Database::builder()
                .create_with_backend(redb::backends::InMemoryBackend::new())
                .map_err(LedgerError::backend)?;
            let write = database.begin_write().map_err(LedgerError::backend)?;
            prepare(&write, 0)?;
            write.commit().map_err(LedgerError::backend)?;
            database
        };
        Ok(Self {
            database,
            buffered: Mutex::new(Vec::new()),
            unnoted: AtomicU64::new(0),
        })
    }

    /// Checks that a ledger can be opened at `path`, creating and writing
    /// nothing: the nearest part of it that exists is a directory, or the
    /// file itself.
    ///
    /// # Errors
    ///
    /// [`LedgerError::Backend`] when a part of the path is a file, or the
    /// path names a directory.
    pub fn inspect(path: &Path) -> Result<(), LedgerError> {
        let refused = |why: &'static str| {
            Err(LedgerError::Backend(Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                why,
            ))))
        };
        if path.is_dir() {
            return refused("the ledger file is a directory");
        }
        match path.ancestors().skip(1).find(|it| it.exists()) {
            Some(existing) if !existing.is_dir() => {
                refused("a part of the ledger file's path is no directory")
            }
            _ => Ok(()),
        }
    }

    /// Holds `written` until the next [`Ledger::flush`], or counts it
    /// unnoted when the buffer is full.
    pub(crate) fn keep(&self, written: Written) {
        let mut buffered = self.buffered.lock().unwrap_or_else(PoisonError::into_inner);
        if buffered.len() < BUFFERED {
            buffered.push(written);
        } else {
            self.unnoted.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// How many records were noted while the buffer was full, and so are
    /// never read back.
    pub(crate) fn unnoted(&self) -> u64 {
        self.unnoted.load(Ordering::Relaxed)
    }

    /// Writes every buffered record to the ledger, and returns how many.
    ///
    /// # Errors
    ///
    /// [`LedgerError::Backend`] when the ledger cannot be written; the
    /// records are then kept for the next flush.
    pub(crate) fn flush(&self) -> Result<usize, LedgerError> {
        let taken =
            std::mem::take(&mut *self.buffered.lock().unwrap_or_else(PoisonError::into_inner));
        if taken.is_empty() {
            return Ok(0);
        }
        match self.write(&taken) {
            Ok(()) => Ok(taken.len()),
            Err(error) => {
                let mut buffered = self.buffered.lock().unwrap_or_else(PoisonError::into_inner);
                let room = BUFFERED.saturating_sub(buffered.len());
                let lost = taken.len().saturating_sub(room);
                buffered.extend(taken.into_iter().take(room));
                self.unnoted
                    .fetch_add(u64::try_from(lost).unwrap_or(u64::MAX), Ordering::Relaxed);
                Err(error)
            }
        }
    }

    /// Writes `records` in one transaction.
    fn write(&self, records: &[Written]) -> Result<(), LedgerError> {
        let write = self.database.begin_write().map_err(LedgerError::backend)?;
        {
            let mut table = write.open_table(WRITTEN).map_err(LedgerError::backend)?;
            for record in records {
                let key = (record.recorded.as_microsecond(), record.request.as_str());
                let mut marks: Vec<Mark> = match table.get(key).map_err(LedgerError::backend)? {
                    Some(held) => serde_json::from_str(held.value())
                        .map_err(|error| LedgerError::Backend(Box::new(error)))?,
                    None => Vec::new(),
                };
                marks.push(record.mark.clone());
                let text = serde_json::to_string(&marks)
                    .map_err(|error| LedgerError::Backend(Box::new(error)))?;
                table
                    .insert(key, text.as_str())
                    .map_err(LedgerError::backend)?;
            }
        }
        write.commit().map_err(LedgerError::backend)
    }

    /// The entries recorded in `[from, to)`, by key.
    ///
    /// # Errors
    ///
    /// [`LedgerError::Backend`] when the ledger cannot be read.
    pub(crate) fn between(
        &self,
        from: i64,
        to: i64,
    ) -> Result<BTreeMap<Key, Vec<Mark>>, LedgerError> {
        let mut entries = BTreeMap::new();
        if from >= to {
            return Ok(entries);
        }
        let read = self.database.begin_read().map_err(LedgerError::backend)?;
        let table = read.open_table(WRITTEN).map_err(LedgerError::backend)?;
        for entry in table
            .range((from, "")..(to, ""))
            .map_err(LedgerError::backend)?
        {
            let (key, value) = entry.map_err(LedgerError::backend)?;
            let (recorded, request) = key.value();
            let marks: Vec<Mark> = serde_json::from_str(value.value())
                .map_err(|error| LedgerError::Backend(Box::new(error)))?;
            entries.insert((recorded, request.to_owned()), marks);
        }
        Ok(entries)
    }

    /// When the first entry recorded at or after `from` was recorded.
    ///
    /// # Errors
    ///
    /// [`LedgerError::Backend`] when the ledger cannot be read.
    pub(crate) fn first_from(&self, from: i64) -> Result<Option<i64>, LedgerError> {
        let read = self.database.begin_read().map_err(LedgerError::backend)?;
        let table = read.open_table(WRITTEN).map_err(LedgerError::backend)?;
        let mut range = table.range((from, "")..).map_err(LedgerError::backend)?;
        match range.next() {
            Some(entry) => Ok(Some(entry.map_err(LedgerError::backend)?.0.value().0)),
            None => Ok(None),
        }
    }

    /// The cursor `name`, when set.
    ///
    /// # Errors
    ///
    /// [`LedgerError::Backend`] when the ledger cannot be read.
    pub(crate) fn cursor(&self, name: &str) -> Result<Option<i64>, LedgerError> {
        let read = self.database.begin_read().map_err(LedgerError::backend)?;
        let table = read.open_table(CURSORS).map_err(LedgerError::backend)?;
        Ok(table
            .get(name)
            .map_err(LedgerError::backend)?
            .map(|value| value.value()))
    }

    /// Every entry a read-back found not whole, with the fault's class.
    ///
    /// # Errors
    ///
    /// [`LedgerError::Backend`] when the ledger cannot be read.
    pub(crate) fn faulted(&self) -> Result<BTreeMap<Key, String>, LedgerError> {
        let read = self.database.begin_read().map_err(LedgerError::backend)?;
        let table = read.open_table(FAULTED).map_err(LedgerError::backend)?;
        let mut faulted = BTreeMap::new();
        for entry in table.iter().map_err(LedgerError::backend)? {
            let (key, value) = entry.map_err(LedgerError::backend)?;
            let (recorded, request) = key.value();
            faulted.insert((recorded, request.to_owned()), value.value().to_owned());
        }
        Ok(faulted)
    }

    /// Records the outcome of one read-back in one transaction: `found`
    /// faulted with their class, `whole` no longer faulted, the cursors
    /// `cursors` set, and every entry recorded before `before` whose
    /// records may all be deleted by `today` dropped with its fault.
    ///
    /// # Errors
    ///
    /// [`LedgerError::Backend`] when the ledger cannot be written.
    pub(crate) fn settle(&self, outcome: &Settled<'_>) -> Result<(), LedgerError> {
        let write = self.database.begin_write().map_err(LedgerError::backend)?;
        {
            let mut faulted = write.open_table(FAULTED).map_err(LedgerError::backend)?;
            for ((recorded, request), class) in outcome.found {
                faulted
                    .insert((*recorded, request.as_str()), *class)
                    .map_err(LedgerError::backend)?;
            }
            for (recorded, request) in outcome.whole {
                faulted
                    .remove((*recorded, request.as_str()))
                    .map_err(LedgerError::backend)?;
            }
            let mut cursors = write.open_table(CURSORS).map_err(LedgerError::backend)?;
            for (name, value) in outcome.cursors {
                cursors
                    .insert(*name, *value)
                    .map_err(LedgerError::backend)?;
            }
            let mut written = write.open_table(WRITTEN).map_err(LedgerError::backend)?;
            let mut ended = Vec::new();
            for entry in written
                .range(..(outcome.before, ""))
                .map_err(LedgerError::backend)?
            {
                let (key, value) = entry.map_err(LedgerError::backend)?;
                let marks: Vec<Mark> = serde_json::from_str(value.value())
                    .map_err(|error| LedgerError::Backend(Box::new(error)))?;
                if marks.iter().all(|mark| mark.ends.as_str() <= outcome.today) {
                    let (recorded, request) = key.value();
                    ended.push((recorded, request.to_owned()));
                }
            }
            for (recorded, request) in &ended {
                written
                    .remove((*recorded, request.as_str()))
                    .map_err(LedgerError::backend)?;
                faulted
                    .remove((*recorded, request.as_str()))
                    .map_err(LedgerError::backend)?;
            }
        }
        write.commit().map_err(LedgerError::backend)
    }
}

/// The outcome of one read-back, as [`Ledger::settle`] records it.
#[derive(Debug)]
pub(crate) struct Settled<'a> {
    /// The entries found not whole, with the fault's class.
    pub(crate) found: &'a [(Key, &'static str)],
    /// The faulted entries found whole again.
    pub(crate) whole: &'a [Key],
    /// The cursors to set.
    pub(crate) cursors: &'a [(&'static str, i64)],
    /// Entries recorded before this, in microseconds, may be dropped.
    pub(crate) before: i64,
    /// Today, as a record writes the first date it may be deleted on: an
    /// entry whose every date is on or before it is dropped.
    pub(crate) today: &'a str,
}

/// The builder of the ledger's missing directories, each readable by the
/// gateway's user alone, as the spool's are.
fn directory_builder() -> std::fs::DirBuilder {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder
}

/// Creates the tables over the layout at version `found`, refusing a newer
/// one, and returns the version it writes.
fn prepare(write: &WriteTransaction, found: u32) -> Result<u32, LedgerError> {
    if found > VERSION {
        return Err(LedgerError::Newer { found });
    }
    write
        .open_table(WRITTEN)
        .map(drop)
        .map_err(LedgerError::backend)?;
    write
        .open_table(FAULTED)
        .map(drop)
        .map_err(LedgerError::backend)?;
    write
        .open_table(CURSORS)
        .map(drop)
        .map_err(LedgerError::backend)?;
    Ok(VERSION)
}

/// The hook that notes each access record the spool stored in the ledger.
#[derive(Debug)]
pub(crate) struct Noting(pub(crate) Arc<Ledger>);

impl Noted for Noting {
    fn noted(&self, record: &[u8]) -> Option<Kept> {
        let written = Written::of_json(record)?;
        let ledger = Arc::clone(&self.0);
        Some(Box::new(move || ledger.keep(written)))
    }
}

#[cfg(test)]
mod tests {
    use jiff::Timestamp;

    use super::{Ledger, Settled, Written};
    use crate::audit::read_back::record::Mark;

    fn written(request: &str, recorded: &str, ends: &str) -> Result<Written, jiff::Error> {
        Ok(Written {
            request: request.to_owned(),
            recorded: recorded.parse::<Timestamp>()?,
            mark: Mark {
                ends: ends.to_owned(),
                labels: vec!["https://example.org/labels|a".to_owned()],
            },
        })
    }

    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "a test asserts, and returns its setup errors"
    )]
    fn an_entry_is_dropped_with_its_fault_once_its_records_may_be_deleted()
    -> Result<(), Box<dyn std::error::Error>> {
        let ledger = Ledger::open(None)?;
        let old = written("old", "2020-01-01T00:00:00Z", "2023-01-02")?;
        let kept = written("kept", "2020-01-01T00:00:01Z", "2040-01-02")?;
        let young = written("young", "2026-01-01T00:00:00Z", "2029-01-02")?;
        for record in [&old, &kept, &young] {
            ledger.keep(record.clone());
        }
        assert_eq!(3, ledger.flush()?);
        let key = (old.recorded.as_microsecond(), old.request.clone());
        ledger.settle(&Settled {
            found: &[(key.clone(), "record-missing")],
            whole: &[],
            cursors: &[],
            before: i64::MIN,
            today: "2026-12-03",
        })?;
        assert_eq!(1, ledger.faulted()?.len());
        let before = "2023-12-03T00:00:00Z"
            .parse::<Timestamp>()?
            .as_microsecond();
        ledger.settle(&Settled {
            found: &[],
            whole: &[],
            cursors: &[("fresh", 7)],
            before,
            today: "2026-12-03",
        })?;
        let left: Vec<String> = ledger
            .between(i64::MIN, i64::MAX)?
            .into_keys()
            .map(|(_, request)| request)
            .collect();
        assert_eq!(vec!["kept".to_owned(), "young".to_owned()], left);
        assert!(
            ledger.faulted()?.is_empty(),
            "the fault goes with its entry"
        );
        assert_eq!(Some(7), ledger.cursor("fresh")?);
        Ok(())
    }

    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "a test asserts, and returns its setup errors"
    )]
    fn a_ledger_file_keeps_its_entries_across_a_restart() -> Result<(), Box<dyn std::error::Error>>
    {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("ledger.redb");
        let record = written("request", "2026-12-01T10:00:00Z", "2029-12-02")?;
        {
            let ledger = Ledger::open(Some(&path))?;
            ledger.keep(record.clone());
            assert_eq!(1, ledger.flush()?);
        }
        let ledger = Ledger::open(Some(&path))?;
        let entries = ledger.between(i64::MIN, i64::MAX)?;
        let held = entries
            .get(&(record.recorded.as_microsecond(), record.request.clone()))
            .ok_or("the entry")?;
        assert_eq!(&vec![record.mark], held);
        Ok(())
    }
}
