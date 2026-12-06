// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The `[store]` table: FerroFED's own PostgreSQL database, shared by every
//! replica, for the state that must both survive a restart and be one on
//! every replica.
//!
//! The database and its login role belong to FerroFED alone, never to a
//! member's CDR. The table names the connection string as `url` or
//! `url_file`, a secret; how many connections the gateway opens,
//! `max_connections`; how long one statement or connection may take,
//! `timeout`, a duration, `10s` unless set; and how often rows past their
//! window are deleted, `sweep_interval`, a duration, `1m` unless set. A
//! connection to a host on the network verifies the server under every
//! profile: its string sets `sslmode=verify-full` with `sslrootcert`, the
//! CA certificates or `system` ([`crate::config::postgres::verified`]).
//!
//! The store is needed in two cases, and a configuration that needs it and
//! sets no `[store]` is refused naming the key that needs it ([`required`]):
//! an issuer declared a national contact point
//! (`[[federation.contact_point]]`), and the stored-query registry
//! on `backend = "postgres"`. Otherwise the gateway runs with no PostgreSQL
//! database. No specification governs the store or its configuration: our
//! own design.

use ferrohealth_config::units;
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::time::Duration;

use ferrohealth_config::removed::Removed;
use ferrohealth_secret::file::read_secret;
use ferrohealth_secret::secret_url::SecretUrl;
use serde::Deserialize;

use ferrofed_identity::profile::Profile;

use crate::config::Config;
use crate::config::error::Error;
use crate::config::postgres::ConnectionString;
use crate::config::stored_queries::Backend;

/// The most connections `max_connections` may open.
// NOTE: no specification governs this: our own design; a gateway's store calls are
// short, and a bound keeps a typo from exhausting the database's connection slots.
pub const MAX_CONNECTIONS: usize = 64;

/// The key the connection string is read from.
const URL: &str = "store.url";

/// The key of the file the connection string is read from.
const URL_FILE: &str = "store.url_file";

/// `[store]` as written.
///
/// `Debug` shows the connection string as [`SecretUrl`] redacts it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
pub struct Store {
    /// The PostgreSQL connection string, a URL or libpq key/value pairs; a
    /// secret. To a host on the network it sets `sslmode=verify-full` with
    /// `sslrootcert`.
    pub url: Option<SecretUrl>,
    /// A file holding [`Store::url`], read at boot.
    pub url_file: Option<PathBuf>,
    /// Retired in 0.0.25: the connection string's `sslrootcert` names the
    /// CA (`config::retired`).
    #[cfg_attr(feature = "schema", schemars(skip))]
    pub ca_file: Removed,
    /// How many connections the gateway opens to the database, 1 to
    /// [`MAX_CONNECTIONS`].
    pub max_connections: usize,
    /// How long one connection, or one statement, may take, a duration;
    /// zero is refused.
    pub timeout: units::Duration,
    /// How often the rows past their window are deleted, a duration; zero
    /// is refused.
    pub sweep_interval: units::Duration,
}

impl Default for Store {
    fn default() -> Self {
        Self {
            url: None,
            url_file: None,
            ca_file: Removed::default(),
            max_connections: 4,
            timeout: units::Duration::from_secs(10),
            sweep_interval: units::Duration::from_mins(1),
        }
    }
}

/// `[store]`, resolved: the connection string read and checked.
///
/// `Debug` redacts the connection string, because [`SecretUrl`] does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreSettings {
    /// The connection string; to a host on the network it verifies the
    /// server.
    pub url: SecretUrl,
    /// How many connections the gateway opens.
    pub max_connections: NonZeroUsize,
    /// How long one connection, or one statement, may take.
    pub timeout: Duration,
    /// How often the rows past their window are deleted.
    pub sweep_interval: Duration,
}

/// A `[store]` the gateway cannot use, or a configuration that needs one.
///
/// No variant carries any part of the connection string.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum StoreFault {
    /// The configuration needs FerroFED's own store and sets no `[store]`.
    #[error(
        "{key} needs FerroFED's own PostgreSQL store, and the configuration sets no [store]; add [store] with url or url_file"
    )]
    Required {
        /// The key that needs the store.
        key: String,
    },
    /// The connection string does not parse.
    ///
    /// The parser's message is not kept: it may quote a character of the
    /// string, which holds a password.
    #[error("{key} is not a PostgreSQL connection string, a URL or libpq key/value pairs")]
    Url {
        /// The key the string was read from.
        key: String,
    },
    /// `max_connections` is outside 1 to [`MAX_CONNECTIONS`].
    #[error("store.max_connections is {value}, outside 1 to {MAX_CONNECTIONS}")]
    Connections {
        /// The value written.
        value: usize,
    },
}

/// Resolves `[store]` of `config`, refusing a configuration that needs the
/// store and sets none ([`required`]).
///
/// # Errors
///
/// [`StoreFault::Required`] naming the key that needs the store when
/// `[store]` is unset; [`Error::Missing`] naming `store.url` when neither it
/// nor `store.url_file` is set; [`StoreFault::Url`] for a connection string
/// that does not read and [`Error::Database`] for one that reaches a host on
/// the network without verifying the server or names roots that do not
/// read, each naming the key it was read from; [`StoreFault::Connections`] and
/// [`Error::Zero`] for a bound out of range; and the secret errors of a
/// `url_file`.
pub fn resolve(config: &Config) -> Result<Option<StoreSettings>, Error> {
    let Some(section) = &config.store else {
        return match required(config) {
            Some(key) => Err(StoreFault::Required { key }.into()),
            None => Ok(None),
        };
    };
    let url = read_secret(URL, section.url.clone(), section.url_file.as_deref())?
        .filter(|url: &SecretUrl| !url.expose().trim().is_empty())
        .ok_or_else(|| Error::Missing {
            key: String::from(URL),
        })?;
    let key = String::from(if section.url_file.is_some() {
        URL_FILE
    } else {
        URL
    });
    let Ok(connection) = ConnectionString::parse(&url) else {
        return Err(StoreFault::Url { key }.into());
    };
    // NOTE: no specification governs this: our own design; the store holds the gateway's own
    // state on every replica, so it is held to the network rule under every profile.
    crate::config::postgres::verified(&key, &url, &connection, Profile::Production)?;
    let max_connections = NonZeroUsize::new(section.max_connections)
        .filter(|count| count.get() <= MAX_CONNECTIONS)
        .ok_or(StoreFault::Connections {
            value: section.max_connections,
        })?;
    Ok(Some(StoreSettings {
        url,
        max_connections,
        timeout: Duration::from_millis(positive("store.timeout", section.timeout.as_millis())?),
        sweep_interval: Duration::from_secs(positive(
            "store.sweep_interval",
            section.sweep_interval.as_secs(),
        )?),
    }))
}

/// The key of the first setting of `config` that needs FerroFED's own
/// store: an issuer declared a national contact point, then the
/// stored-query registry on the `postgres` backend.
#[must_use]
pub fn required(config: &Config) -> Option<String> {
    // NOTE: no specification governs this: our own design; a contact point's limits must
    // hold across replicas and restarts, so its issuer is never served without the store.
    let contact_point = (!config.federation.contact_point.is_empty())
        .then(|| String::from("federation.contact_point[0]"));
    contact_point.or_else(|| {
        (config.stored_queries.backend == Some(Backend::Postgres))
            .then(|| String::from("stored_queries.backend"))
    })
}

/// `value` of `key`, refused at zero.
fn positive(key: &str, value: u64) -> Result<u64, Error> {
    if value == 0 {
        return Err(Error::Zero {
            key: key.to_owned(),
        });
    }
    Ok(value)
}
