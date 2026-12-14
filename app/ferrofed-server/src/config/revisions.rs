// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The `[config]` table: whether the configuration is also kept as
//! versioned revisions an operator saves, applies and rolls back on the
//! admin listener, and where those revisions are kept.
//!
//! `ui = "off"`, the default, leaves the gateway configured by its file and
//! environment alone, and every other key of the table is refused under it.
//! `ui = "managed"` keeps the revisions in a store (`crate::revision`):
//!
//! - `redb`, the default: the embedded store file `path` names, which one
//!   gateway process opens at a time;
//! - `postgres`: one PostgreSQL database every replica shares, reached at the
//!   connection string `url` or `url_file` holds, a secret, which under
//!   `profile = "production"` sets `sslmode=verify-full` with `sslrootcert`
//!   to a host on the network. It is never FerroFED's own store of
//!   `[store]`, which holds no configuration.
//!
//! Under `managed`, `poll` sets how often each gateway reads the running
//! mark, to apply a revision another replica marked running ([`poll`]), and
//! [`policy`] reads what a revision that changes an onward credential or a
//! binding section takes: its confirmation window `confirm`, the
//! resources `approval` names for a second operator's approval, and the
//! directory `secrets_dir` a secret value is written to.
//!
//! The table is part of the bootstrap core, which a revision never holds
//! ([`crate::config::tree::CORE`]). No specification governs this: our own
//! design.

#![cfg_attr(
    feature = "schema",
    expect(
        clippy::disallowed_types,
        reason = "the `schema` feature's schemars derive expands to serde_json::Map"
    )
)]

use ferrohealth_config::units;
use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use ferrofed_identity::profile::Profile;
use ferrohealth_secret::secret_url::SecretUrl;
use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::config::error::Error;
use crate::config::postgres::ConnectionString;
use crate::config::revision_policy::Policy;
use ferrohealth_secret::file::read_secret;

/// Whether the configuration is managed as revisions, `config.ui`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum Ui {
    /// The file and the environment alone configure the gateway, as they
    /// always have.
    #[default]
    Off,
    /// The configuration is also kept as revisions on the admin listener.
    Managed,
}

impl Ui {
    /// The value as `config.ui` spells it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Managed => "managed",
        }
    }
}

/// The backend the revisions are kept in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    /// The embedded `redb` store file, for one gateway process.
    #[default]
    Redb,
    /// A PostgreSQL database several gateway replicas share.
    Postgres,
}

impl Backend {
    /// The backend as `config.backend` spells it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Redb => "redb",
            Self::Postgres => "postgres",
        }
    }
}

impl fmt::Display for Backend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// The `[config]` table, as written.
///
/// `Debug` shows the connection string as [`SecretUrl`] redacts it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
pub struct Revisions {
    /// Whether the configuration is managed as revisions: `off`, the
    /// default, or `managed`.
    pub ui: Ui,
    /// The backend of the revision store; `redb` when the table sets none.
    pub backend: Option<Backend>,
    /// The `redb` store file, created when it does not exist.
    pub path: Option<PathBuf>,
    /// The PostgreSQL connection string of the `postgres` backend, a URL or
    /// libpq key/value pairs; a secret.
    pub url: Option<SecretUrl>,
    /// A file holding [`Revisions::url`], read at boot.
    pub url_file: Option<PathBuf>,
    /// How often, the gateway reads the store's running
    /// mark, to apply a revision another replica marked running; 5000 when
    /// the table sets none.
    pub poll: Option<units::Duration>,
    /// How long, an applied revision that changed an
    /// onward credential or a binding section awaits an operator's
    /// confirmation before the gateway rolls it back; 120000 when the
    /// table sets none.
    pub confirm: Option<units::Duration>,
    /// The resource kinds and resources a revision changes only once an
    /// operator other than its author approved it.
    pub approval: Vec<String>,
    /// The directory a secret value the operator console sends is written
    /// to, a new file per value; unset, the console sets a secret only by a
    /// reference to a file.
    pub secrets_dir: Option<PathBuf>,
}

/// The store the revisions are kept in, resolved.
///
/// `Debug` redacts the connection string, because [`SecretUrl`] does.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Store {
    /// The `redb` store file.
    Redb(PathBuf),
    /// The PostgreSQL connection string.
    Postgres(SecretUrl),
}

impl Store {
    /// The backend this store is opened with.
    #[must_use]
    pub const fn backend(&self) -> Backend {
        match self {
            Self::Redb(_) => Backend::Redb,
            Self::Postgres(_) => Backend::Postgres,
        }
    }

    /// Whether `other` opens the same store.
    #[must_use]
    pub fn same_as(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Redb(a), Self::Redb(b)) => a == b,
            (Self::Postgres(a), Self::Postgres(b)) => a == b,
            _ => false,
        }
    }
}

/// Why the `[config]` table is refused.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum RevisionsFault {
    /// A store key is set while `config.ui` is `off`.
    #[error(
        "{key} is set while config.ui = \"off\"; the revision store is read only under config.ui = \"managed\""
    )]
    Off {
        /// The key that is set.
        key: &'static str,
    },
    /// A key the chosen backend does not read is set.
    #[error("{key} is not read by config.backend = \"{backend}\"")]
    Key {
        /// The key that is set.
        key: &'static str,
        /// The backend chosen.
        backend: Backend,
    },
    /// `config.poll` is outside the bounds it is read within.
    #[error(
        "config.poll is {value} ms; it must be from {POLL_MIN_MS} to {POLL_MAX_MS} milliseconds"
    )]
    Poll {
        /// The value set.
        value: u64,
    },
    /// The PostgreSQL connection string does not parse; the parser's message
    /// is not kept, since it may quote the password.
    #[error("{key} is not a PostgreSQL connection string, a URL or libpq key/value pairs")]
    Url {
        /// The key the string was read from.
        key: &'static str,
    },
    /// `config.ui = "managed"` without the admin listener its revision API
    /// is served on.
    #[error(
        "config.ui = \"managed\" serves its revisions on the admin listener; set metrics.listen"
    )]
    NoAdminListener,
    /// A configuration under `config.ui = "managed"` holds a secret inline,
    /// which a revision never holds.
    #[error(
        "{key} holds a secret inline, and under config.ui = \"managed\" a revision holds a secret only as a reference to a file: set its _file sibling"
    )]
    InlineSecret {
        /// The dotted key of the secret, never its value.
        key: String,
    },
    /// The configuration file sets a resource the operator console owns,
    /// which only a configuration revision holds.
    #[error(
        "{key} is owned by the operator console and held only in a configuration revision; the configuration file does not set it"
    )]
    ConsoleKeyInFile {
        /// The dotted key.
        key: String,
    },
    /// `[[registry.members]]` is set without `registry.document`: the
    /// console's members join a registry document, and a care services
    /// directory is the whole registry.
    #[error(
        "registry.members joins the members of registry.document, which is unset; a care services directory is the whole registry"
    )]
    MembersWithoutDocument,
    /// `config.confirm` is outside the bounds it is read within.
    #[error(
        "config.confirm is {value} ms; it must be from {CONFIRM_MIN_MS} to {CONFIRM_MAX_MS} milliseconds"
    )]
    Confirm {
        /// The value set.
        value: u64,
    },
    /// An entry of `config.approval` names no kind and no resource.
    #[error(transparent)]
    Approval(#[from] crate::config::revision_policy::UnknownRule),
    /// `config.secrets_dir` is no absolute path of a directory.
    #[error("config.secrets_dir is not an absolute path to a directory that exists")]
    SecretsDir,
}

/// Resolves `[config]` of `config`: the revision store when the
/// configuration is managed, and `None` when it is not.
///
/// # Errors
///
/// [`RevisionsFault::Off`] for a store key under `ui = "off"`,
/// [`RevisionsFault::NoAdminListener`] for `managed` without
/// `metrics.listen`, [`RevisionsFault::Key`] for a key the backend does not
/// read, [`Error::Missing`] naming `config.path` or `config.url` when the
/// backend needs it, [`RevisionsFault::Url`] for a connection string that
/// does not read, [`Error::Database`] for one whose `sslrootcert` does not
/// read or, under `profile = "production"`, that reaches a host on the
/// network without verifying the server, and the secret errors of a
/// `url_file`.
pub fn resolve(config: &Config) -> Result<Option<Store>, Error> {
    let section = &config.revisions;
    let keys = [
        ("config.backend", section.backend.is_some()),
        ("config.path", section.path.is_some()),
        ("config.url", section.url.is_some()),
        ("config.url_file", section.url_file.is_some()),
    ];
    if section.ui == Ui::Off {
        // NOTE: no specification governs this: our own design; with the switch off
        // nothing of the store is read, so a key that would configure it is refused.
        return match keys.iter().find(|(_, set)| *set) {
            Some((key, _)) => Err(RevisionsFault::Off { key }.into()),
            None => match [
                ("config.poll", section.poll.is_some()),
                ("config.confirm", section.confirm.is_some()),
                ("config.approval", !section.approval.is_empty()),
                ("config.secrets_dir", section.secrets_dir.is_some()),
            ]
            .iter()
            .find(|(_, set)| *set)
            {
                Some((key, _)) => Err(RevisionsFault::Off { key }.into()),
                None => Ok(None),
            },
        };
    }
    if config.metrics.listen.is_none() {
        return Err(RevisionsFault::NoAdminListener.into());
    }
    let backend = section.backend.unwrap_or_default();
    let store = match backend {
        Backend::Redb => {
            refuse_keys(&keys[2..], backend)?;
            match &section.path {
                Some(path) if !path.as_os_str().is_empty() => Store::Redb(path.clone()),
                Some(_) | None => {
                    return Err(Error::Missing {
                        key: String::from("config.path"),
                    });
                }
            }
        }
        Backend::Postgres => {
            refuse_keys(&keys[1..2], backend)?;
            Store::Postgres(url(section, config.profile)?)
        }
    };
    Ok(Some(store))
}

/// The shortest `config.poll` read, in milliseconds.
pub const POLL_MIN_MS: u64 = 100;

/// The longest `config.poll` read, in milliseconds: ten minutes.
pub const POLL_MAX_MS: u64 = 600_000;

/// How often the gateway reads the store's running mark, `config.poll`:
/// 5000 ms when the table sets none.
///
/// # Errors
///
/// [`RevisionsFault::Poll`] for a value under [`POLL_MIN_MS`] or over
/// [`POLL_MAX_MS`].
pub fn poll(section: &Revisions) -> Result<Duration, Error> {
    // NOTE: no specification governs this: our own design; five seconds keeps a
    // replica out of step briefly at one small read of the mark per replica.
    let value = section.poll.map_or(5_000, units::Duration::as_millis);
    if !(POLL_MIN_MS..=POLL_MAX_MS).contains(&value) {
        return Err(RevisionsFault::Poll { value }.into());
    }
    Ok(Duration::from_millis(value))
}

/// Refuses the first of `keys` that is set, which `backend` does not read.
fn refuse_keys(keys: &[(&'static str, bool)], backend: Backend) -> Result<(), Error> {
    match keys.iter().find(|(_, set)| *set) {
        Some((key, _)) => Err(RevisionsFault::Key { key, backend }.into()),
        None => Ok(()),
    }
}

/// The connection string of the `postgres` backend, checked to read, its
/// `sslrootcert` to hold certificates and, under `profile = "production"`,
/// to verify a host on the network.
fn url(section: &Revisions, profile: Profile) -> Result<SecretUrl, Error> {
    let url = read_secret(
        "config.url",
        section.url.clone(),
        section.url_file.as_deref(),
    )?
    .filter(|url: &SecretUrl| !url.expose().trim().is_empty())
    .ok_or_else(|| Error::Missing {
        key: String::from("config.url"),
    })?;
    let key = if section.url_file.is_some() {
        "config.url_file"
    } else {
        "config.url"
    };
    let Ok(connection) = ConnectionString::parse(&url) else {
        return Err(RevisionsFault::Url { key }.into());
    };
    crate::config::postgres::verified(key, &url, &connection, profile)?;
    Ok(url)
}

/// Refuses `tree`, the merged configuration, when the configuration is
/// managed and a part a revision holds carries a secret inline
/// ([`crate::config::tree::inline_secrets`]).
///
/// # Errors
///
/// [`RevisionsFault::InlineSecret`] naming the first such key.
pub fn check_tree(store: Option<&Store>, tree: &toml::Table) -> Result<(), Error> {
    if store.is_none() {
        return Ok(());
    }
    let (_core, revision) = crate::config::tree::split(tree);
    match crate::config::tree::inline_secrets(&revision)
        .into_iter()
        .next()
    {
        Some(key) => Err(RevisionsFault::InlineSecret { key }.into()),
        None => Ok(()),
    }
}

/// The shortest `config.confirm` read, in milliseconds.
pub const CONFIRM_MIN_MS: u64 = 1_000;

/// The longest `config.confirm` read, in milliseconds: one hour.
pub const CONFIRM_MAX_MS: u64 = 3_600_000;

/// Reads what a revision that changes a credential or a binding section
/// takes from `section`.
///
/// That is its confirmation window, the resources that take a second
/// operator's approval, and where a secret value is written.
///
/// # Errors
///
/// [`RevisionsFault::Confirm`] for a `confirm` outside
/// [`CONFIRM_MIN_MS`] to [`CONFIRM_MAX_MS`], [`RevisionsFault::Approval`]
/// for an entry of `approval` that names nothing, and
/// [`RevisionsFault::SecretsDir`] for a `secrets_dir` that is no absolute
/// path to a directory.
pub fn policy(section: &Revisions) -> Result<Policy, Error> {
    let defaults = Policy::default();
    let confirm = match section.confirm.map(units::Duration::as_millis) {
        None => defaults.confirm,
        Some(value) if (CONFIRM_MIN_MS..=CONFIRM_MAX_MS).contains(&value) => {
            Duration::from_millis(value)
        }
        Some(value) => return Err(RevisionsFault::Confirm { value }.into()),
    };
    let approval = section
        .approval
        .iter()
        .map(|entry| entry.parse().map_err(RevisionsFault::from))
        .collect::<Result<Vec<_>, _>>()?;
    let secrets_dir = match &section.secrets_dir {
        None => None,
        Some(dir) if dir.is_absolute() && dir.is_dir() => Some(dir.clone()),
        Some(_) => return Err(RevisionsFault::SecretsDir.into()),
    };
    Ok(Policy {
        confirm,
        approval,
        secrets_dir,
    })
}
