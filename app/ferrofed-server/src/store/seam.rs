// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The store's test seam: a statement that holds a connection, and a probe write.
//!
//! A test fills the connections, queues a call behind them and reads whether
//! it wrote (#2191). Compiled only with the `test-seam` feature. No
//! specification governs this: our own design.

use std::time::Duration;

use ferrofed_registry::definition::store::StoreError;

use super::Store;
use super::connection::backend;

/// The schema the probe table lives in, apart from the store's own.
pub const SCHEMA: &str = "ferrofed_seam";

impl Store {
    /// Holds one connection for `held`, as a long statement would.
    ///
    /// # Errors
    ///
    /// The errors of a store call.
    pub async fn seam_hold(&self, held: Duration) -> Result<(), StoreError> {
        let seconds = held.as_secs_f64();
        self.call_async(move |client| {
            Box::pin(async move {
                client
                    .execute("SELECT pg_sleep($1)", &[&seconds])
                    .await
                    .map(drop)
                    .map_err(backend)
            })
        })
        .await
    }

    /// Writes one probe row under `key` into the probe table, creating it
    /// when absent.
    ///
    /// # Errors
    ///
    /// The errors of a store call.
    pub async fn seam_write(&self, key: String) -> Result<(), StoreError> {
        self.call_async(move |client| {
            Box::pin(async move {
                client
                    .batch_execute(&format!(
                        "CREATE SCHEMA IF NOT EXISTS {SCHEMA}; \
                         CREATE TABLE IF NOT EXISTS {SCHEMA}.probe (key text NOT NULL)"
                    ))
                    .await
                    .map_err(backend)?;
                client
                    .execute(
                        &format!("INSERT INTO {SCHEMA}.probe (key) VALUES ($1)"),
                        &[&key],
                    )
                    .await
                    .map(drop)
                    .map_err(backend)
            })
        })
        .await
    }
}
