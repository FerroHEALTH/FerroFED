// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The release floor of FerroFED's PostgreSQL databases, PostgreSQL 18.
//!
//! The store of `[store]` and the shared revision store refuse a server older than
//! PostgreSQL 18 before they migrate, reading `server_version_num`
//! (<https://www.postgresql.org/docs/18/runtime-config-preset.html>).
//! PostgreSQL 19 is the default the tests and the quickstart run. No
//! specification governs the floor: our own design, the floor every
//! FerroHEALTH product keeps.

use ferrofed_registry::definition::store::StoreError;
use tokio_postgres::Client;

use crate::store::connection::backend;

/// The oldest PostgreSQL the stores run on, as a `server_version_num`.
pub const MINIMUM: i32 = 180_000;

/// Reads the server's release.
const RELEASE: &str = "SELECT current_setting('server_version_num')::int";

/// A server older than [`MINIMUM`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error(
    "the database runs PostgreSQL server_version_num {found}, and FerroFED needs {required} or newer"
)]
pub struct UnsupportedServer {
    /// The `server_version_num` the server reported.
    pub found: i32,
    /// [`MINIMUM`].
    pub required: i32,
}

/// Refuses `client`'s server when it runs a PostgreSQL older than
/// [`MINIMUM`].
///
/// # Errors
///
/// [`StoreError::Backend`] with [`UnsupportedServer`] for an older server,
/// and for a read that fails.
pub async fn check(client: &Client) -> Result<(), StoreError> {
    let found: i32 = client
        .query_one(RELEASE, &[])
        .await
        .map_err(backend)?
        .try_get(0)
        .map_err(backend)?;
    supported(found).map_err(backend)
}

/// Refuses a `server_version_num` older than [`MINIMUM`].
fn supported(found: i32) -> Result<(), UnsupportedServer> {
    if found < MINIMUM {
        return Err(UnsupportedServer {
            found,
            required: MINIMUM,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{UnsupportedServer, supported};

    #[test]
    fn a_server_older_than_postgresql_18_is_refused_with_both_versions() {
        let refused = supported(170_009).unwrap_err();
        assert_eq!(
            UnsupportedServer {
                found: 170_009,
                required: 180_000
            },
            refused
        );
        assert_eq!(
            "the database runs PostgreSQL server_version_num 170009, and FerroFED needs 180000 or newer",
            refused.to_string()
        );
    }

    #[test]
    fn postgresql_18_19_and_newer_are_accepted() {
        for found in [180_000, 180_007, 190_000, 200_000] {
            assert_eq!(Ok(()), supported(found), "{found}");
        }
    }
}
