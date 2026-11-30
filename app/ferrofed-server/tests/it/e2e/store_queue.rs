// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! FerroFED's own store under load, against a real PostgreSQL 19 (#2191):
//! with every connection held, a call past the queue's capacity is refused
//! as busy at once; a call whose caller stopped waiting before a connection
//! took it never runs, so its write is never made; and a call that waited
//! past its budget for a connection is refused unrun. No specification
//! governs the store: our own design.

use std::num::NonZeroUsize;
use std::time::Duration;

use ferrofed_registry::definition::store::StoreError;
use ferrofed_server::config::store::StoreSettings;
use ferrofed_server::store::Store;
use ferrofed_server::store::connection::QUEUED_PER_CONNECTION;
use ferrofed_server::store::seam::SCHEMA;
use ferrofed_testkit::containers::{self, database};

use crate::e2e::TestResult;
use crate::e2e::store::{column, store_settings};
use crate::support::chain;

/// The settings of a store over one connection with `timeout` as its
/// budget, on the database `name` of `server`.
fn one_connection(
    server: &database::PostgresTls,
    name: &str,
    dir: &std::path::Path,
    timeout: Duration,
) -> Result<StoreSettings, Box<dyn std::error::Error>> {
    Ok(StoreSettings {
        max_connections: NonZeroUsize::MIN,
        timeout,
        ..store_settings(server, name, dir)?
    })
}

/// How many probe rows the database at `url` holds under `key`.
async fn written(url: &str, key: &str) -> Result<usize, Box<dyn std::error::Error>> {
    let exists = column(
        url,
        &format!("SELECT (to_regclass('{SCHEMA}.probe') IS NOT NULL)::text"),
    )
    .await?;
    if exists != [String::from("true")] {
        return Ok(0);
    }
    let count = column(
        url,
        &format!("SELECT count(*)::text FROM {SCHEMA}.probe WHERE key = '{key}'"),
    )
    .await?;
    Ok(count.first().map_or(Ok(0), |count| count.parse())?)
}

/// Waits until a call holding the one connection has started.
async fn held_started() {
    tokio::time::sleep(Duration::from_millis(300)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_call_past_the_queue_capacity_is_refused_as_busy_at_once() -> TestResult {
    if !containers::e2e_enabled() {
        return Ok(());
    }
    let server = database::postgres_tls("store_busy", &[]).await?;
    let dir = tempfile::tempdir()?;
    let settings = one_connection(&server, "store_busy", dir.path(), Duration::from_secs(5))?;
    let store = tokio::task::block_in_place(|| Store::open(&settings))?;
    let holder = store.clone();
    let held = tokio::spawn(async move { holder.seam_hold(Duration::from_secs(3)).await });
    held_started().await;
    let mut queued = Vec::new();
    for _ in 0..QUEUED_PER_CONNECTION {
        let waiting = store.clone();
        queued.push(tokio::spawn(async move { waiting.ping().await }));
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    let started = std::time::Instant::now();
    let refused = store
        .ping()
        .await
        .err()
        .ok_or("a call past the queue's capacity is refused")?;
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "refused at once, not after a wait"
    );
    assert!(matches!(refused, StoreError::Backend(_)), "{refused:?}");
    assert!(chain(&refused).contains("busy"), "{}", chain(&refused));
    held.await??;
    for call in queued {
        call.await??;
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_call_whose_caller_stopped_waiting_writes_nothing() -> TestResult {
    if !containers::e2e_enabled() {
        return Ok(());
    }
    let server = database::postgres_tls("store_abandoned", &[]).await?;
    let dir = tempfile::tempdir()?;
    let settings = one_connection(
        &server,
        "store_abandoned",
        dir.path(),
        Duration::from_secs(5),
    )?;
    let store = tokio::task::block_in_place(|| Store::open(&settings))?;
    let holder = store.clone();
    let held = tokio::spawn(async move { holder.seam_hold(Duration::from_secs(2)).await });
    held_started().await;
    let abandoned = tokio::time::timeout(
        Duration::from_millis(200),
        store.seam_write(String::from("abandoned")),
    )
    .await;
    assert!(abandoned.is_err(), "the caller stopped waiting");
    held.await??;
    store.seam_write(String::from("kept")).await?;
    let url = server.plain_url("store_abandoned");
    assert_eq!(
        1,
        written(&url, "kept").await?,
        "a call still awaited is written"
    );
    assert_eq!(
        0,
        written(&url, "abandoned").await?,
        "a call whose caller stopped waiting never ran"
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_call_that_waited_past_its_budget_is_refused_unrun() -> TestResult {
    if !containers::e2e_enabled() {
        return Ok(());
    }
    let server = database::postgres_tls("store_deadline", &[]).await?;
    let dir = tempfile::tempdir()?;
    let settings = one_connection(
        &server,
        "store_deadline",
        dir.path(),
        Duration::from_secs(2),
    )?;
    let store = tokio::task::block_in_place(|| Store::open(&settings))?;
    let (first, second) = (store.clone(), store.clone());
    let holds = [
        tokio::spawn(async move { first.seam_hold(Duration::from_millis(1500)).await }),
        tokio::spawn(async move { second.seam_hold(Duration::from_millis(1500)).await }),
    ];
    held_started().await;
    let refused = store
        .seam_write(String::from("late"))
        .await
        .err()
        .ok_or("a call that waited past its budget is refused")?;
    assert!(
        chain(&refused).contains("did not run"),
        "{}",
        chain(&refused)
    );
    for hold in holds {
        hold.await??;
    }
    let url = server.plain_url("store_deadline");
    assert_eq!(
        0,
        written(&url, "late").await?,
        "the late call wrote nothing"
    );
    Ok(())
}
