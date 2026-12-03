// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! A `redb` file written by redb 4 opens, reads and takes writes under
//! redb 5.
//!
//! `tests/fixtures/redb-4/definitions.redb` was written with redb 4.6.0 by
//! [`RedbStore::insert_if_absent`] of the three [`definitions`], and
//! `tests/fixtures/redb-4/revisions.redb` by [`RedbRevisions::save`] of the
//! two [`draft`]s, [`RedbRevisions::swap_current`] to the second and
//! [`RedbRevisions::approve`] of it by [`operator`]. redb 5.0 keeps file
//! format version 3 and changes only the encoding of `Option<&str>`,
//! `Option<String>`, `Option<bool>` and `Option<char>`, which no table of
//! either store holds (redb `CHANGELOG.md`, 5.0.0, Breaking changes), so a
//! gateway keeps its stored queries and its configuration revisions across
//! the move.
#![expect(
    clippy::panic_in_result_fn,
    reason = "test assertions in tests that return their setup errors"
)]

use std::path::{Path, PathBuf};

use ferrofed_operator_api::revision::{Author, Current, Origin, Outcome, RevisionId};
use ferrofed_registry::definition::store::{DefinitionStore as _, Insertion};
use ferrofed_registry::definition::{StoredDefinition, query_name};
use ferrofed_server::revision::embedded::RedbRevisions;
use ferrofed_server::revision::{Draft, RevisionStore as _, Saved, Swapped};
use ferrofed_server::stored::embedded::RedbStore;
use jiff::Timestamp;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// The definitions the fixture holds, in the order the store loads them.
fn definitions() -> Result<Vec<StoredDefinition>, Box<dyn std::error::Error>> {
    let saved: Timestamp = "2026-09-04T00:00:00Z".parse()?;
    let aql = "SELECT e/ehr_id/value FROM EHR e";
    Ok(vec![
        StoredDefinition::new(
            query_name("org.example::blood_pressure")?,
            "1.0.0".parse()?,
            aql.to_owned(),
            saved,
        ),
        StoredDefinition::new(
            query_name("org.example::blood_pressure")?,
            "1.1.0".parse()?,
            format!("{aql} LIMIT 10"),
            saved,
        ),
        StoredDefinition::new(
            query_name("org.example::weight")?,
            "1.0.0".parse()?,
            aql.to_owned(),
            saved,
        ),
    ])
}

/// The operator who approved the second revision.
fn operator() -> Author {
    Author::Operator {
        issuer: String::from("https://issuer.example.org"),
        subject: String::from("synthetic-operator"),
    }
}

/// A draft by the file with the configuration `toml`.
fn draft(toml: &str) -> Draft {
    Draft {
        origin: Origin::File,
        restores: None,
        author: Author::File,
        at: Timestamp::UNIX_EPOCH,
        reason: String::from("synthetic"),
        toml: toml.to_owned(),
        console: Vec::new(),
    }
}

/// The mark of `revision` over `previous`.
fn mark(revision: RevisionId, previous: Option<RevisionId>) -> Current {
    Current {
        revision,
        previous,
        outcome: Outcome::Applied,
        needs_restart: Vec::new(),
        applied_by: Author::File,
        applied_at: Timestamp::UNIX_EPOCH,
        awaiting: None,
        confirmed: None,
    }
}

/// A copy of the fixture `name` in `dir`, which the test may write to.
fn copied(dir: &Path, name: &str) -> Result<PathBuf, std::io::Error> {
    let path = dir.join(name);
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/redb-4")
            .join(name),
        &path,
    )?;
    Ok(path)
}

#[test]
fn a_stored_query_registry_written_by_redb_4_reads_and_takes_writes() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = copied(dir.path(), "definitions.redb")?;
    let held = definitions()?;
    let newer = StoredDefinition::new(
        query_name("org.example::weight")?,
        "1.1.0".parse()?,
        String::from("SELECT e/ehr_id/value FROM EHR e LIMIT 5"),
        Timestamp::UNIX_EPOCH,
    );
    {
        let store = RedbStore::open(&path)?;
        assert_eq!(held, store.load()?);
        assert_eq!(
            held.get(..2).ok_or("two versions")?,
            store
                .load_named(&query_name("org.example::blood_pressure")?)?
                .as_slice()
        );
        let first = held.first().ok_or("a definition")?;
        assert_eq!(
            Insertion::Held,
            store.insert_if_absent(first)?,
            "a held version stays held"
        );
        assert_eq!(Insertion::Stored, store.insert_if_absent(&newer)?);
    }
    let store = RedbStore::open(&path)?;
    let mut expected = held;
    expected.push(newer);
    assert_eq!(expected, store.load()?, "the write is kept across a reopen");
    Ok(())
}

#[test]
fn a_revision_store_written_by_redb_4_reads_and_takes_writes() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = copied(dir.path(), "revisions.redb")?;
    let first = RevisionId::FIRST;
    let second = RevisionId::new(2).ok_or("a revision number")?;
    let third = RevisionId::new(3).ok_or("a revision number")?;
    {
        let store = RedbRevisions::open(&path)?;
        assert_eq!(Some(second), store.head()?);
        let history = store.history()?;
        assert_eq!(
            vec![
                draft("a = 1\n").numbered(first, None),
                draft("a = 2\n").numbered(second, Some(first))
            ],
            history
        );
        assert_eq!(Some(mark(second, Some(first))), store.current()?);
        let approvals = store.approvals(second)?;
        assert_eq!(1, approvals.len());
        assert_eq!(
            Some(&operator()),
            approvals.first().map(|signed| &signed.by)
        );
        assert_eq!(0, store.approvals(first)?.len(), "no approval of the first");
        let Saved::Stored(saved) = store.save(Some(second), draft("a = 3\n"))? else {
            return Err("a save on the newest is stored under redb 5".into());
        };
        assert_eq!(third, saved.id);
        assert_eq!(
            Swapped::Swapped,
            store.swap_current(Some(second), &mark(third, Some(second)))?
        );
    }
    let store = RedbRevisions::open(&path)?;
    assert_eq!(
        Some(third),
        store.head()?,
        "the write is kept across a reopen"
    );
    assert_eq!(Some(mark(third, Some(second))), store.current()?);
    Ok(())
}
