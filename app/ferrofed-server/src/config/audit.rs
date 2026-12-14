// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! Where the access records and the IHE binding's BALP records go, `[audit]`.
//!
//! The access log of every federated query, stored-query execution, routed
//! read and routed write writes its records here (`crate::access`;
//! Regulation (EU) 2025/327 Annex II 3.2) in every build, so a gateway with
//! a registry needs a destination outside development whatever its
//! bindings. Under the IHE binding the PIXm ITI-83 (`[pixm]`), PDQm ITI-78
//! and ITI-119 (`[pdqm]`), mCSD ITI-90 and ITI-91 (`[registry.mcsd]`), and
//! PMIR ITI-93 and ITI-94 (`[pmir]`) transactions are recorded here too.
//!
//! ```toml
//! [audit]
//! destination = "repository"
//!
//! [audit.repository]
//! hostname = "gateway.example.org"
//! spool_dir = "/var/lib/ferrofed/audit-feed-spool"
//! ledger_file = "/var/lib/ferrofed/audit-read-back.redb"
//!
//! [audit.repository.endpoint]
//! url = "https://arr.example.org/fhir"
//!
//! [audit.repository.endpoint.tls]
//! client_identity_file = "/run/secrets/atna-client.pem"
//! trust_roots_file = "/etc/ferrofed/atna-roots.pem"
//! ```
//!
//! The repository is reached through `ferrohealth-smart`'s outbound client,
//! built from `[audit.repository.endpoint]`: its URL, its timeouts, its TLS,
//! its credential and its `retry` table, whose `max_backoff` is the wait
//! between two delivery rounds.
//!
//! Each profile defines its records as a BALP `AuditEvent` (PIXm
//! §2:3.83.5.1, PDQm §2:3.78.5.1 and §2:3.119.5.1, mCSD §2:3.90.5.1 and
//! §2:3.91.5.1, PMIR §2:3.93.5.1 and §2:3.94.5.1), which BALP sends over the ATX: FHIR Feed Option of ITI-20
//! (BALP §1:52.1.1.1): `destination = "repository"` posts each record to
//! the Audit Record Repository's FHIR base, `log` writes it to the
//! `ferrofed::audit` log target without a patient identifier or a caller,
//! which outside development a gateway with a registry refuses, and `off`,
//! which only `profile = "development"` admits, records nothing. The
//! repository is reached over `https`; plain `http` is admitted under
//! development alone, through the protected-payload policy of
//! [`transport`]: every record names the patient.
//! A record is stored in the spool before it is delivered; outside
//! development the spool is a directory, which survives a restart.
//!
//! Every `read_back_every` the gateway searches the repository with ITI-81
//! for the access records it delivered (IHE `RESTful` ATNA §3.81) and
//! compares each with what it wrote, kept in the ledger at `ledger_file`,
//! which outside development is required (`crate::audit::read_back`). No
//! specification governs the shape of the table: our own design.

#![cfg_attr(
    feature = "schema",
    expect(
        clippy::disallowed_types,
        reason = "the `schema` feature's schemars derive expands to serde_json::Map"
    )
)]

use ferrohealth_config::units;
use ferrohealth_smart::config::TlsBuilder as _;
use ferrohealth_smart::config::endpoint::{EndpointSection, RetrySection};
use std::path::PathBuf;

use ferrofed_identity::profile::Profile;
use ihe_atna::atna::spool::Bounds;
use ihe_atna::balp::{NetworkAddress, Observer};
use serde::Deserialize;
use url::Url;

use crate::config::Config;
use crate::config::error::Error;
use crate::config::error::access_log::AccessLogFault;
use crate::config::settings::Settings;
use crate::config::transport::{self, CleartextError, ProtectedSite};

/// Where audit records go: the `destination` of `[audit]`, and the `audit`
/// of the IHE binding's `[xcpd]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum AuditDestination {
    /// The Audit Record Repository the table's own repository section
    /// names.
    Repository,
    /// A structured event at the `ferrofed::audit` log target, without a
    /// patient identifier, for a deployment that routes its log to its audit
    /// repository.
    Log,
    /// No record: development only.
    Off,
}

impl AuditDestination {
    /// The value as the configuration and `OPTIONS {base}/` spell it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Repository => "repository",
            Self::Log => "log",
            Self::Off => "off",
        }
    }
}

/// `[audit]`, as the configuration writes it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
pub struct Audit {
    /// Where the records go: `repository`, `log`, or `off`, which only
    /// `profile = "development"` admits. Outside development it has no
    /// default once a registry, or a binding section that records here, is
    /// configured, and a registry needs `repository`.
    pub destination: Option<AuditDestination>,
    /// The Audit Record Repository, under `destination = "repository"`.
    pub repository: Option<FeedRepository>,
}

/// `[audit.repository]`, as the configuration writes it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
pub struct FeedRepository {
    /// The repository's FHIR base and how it is reached: `https`, `http`
    /// under development only.
    pub endpoint: EndpointSection,
    /// The machine name or IP address each record names as the gateway's
    /// network address.
    pub hostname: String,
    /// The name each record gives the gateway (`source.observer` and its
    /// agent's `who`), the hostname when unset.
    pub source_id: Option<String>,
    /// `source.site`, when the deployment names one.
    pub enterprise_site: Option<String>,
    /// The spool directory; required outside development.
    pub spool_dir: Option<PathBuf>,
    /// The most bytes the spool holds.
    pub spool_max_size: units::ByteSize,
    /// The most records the spool holds.
    pub spool_max_events: usize,
    /// The longest storing one record in the spool may take, 10 s by
    /// default; a record not stored by then, or by the end of its exchange's
    /// time if that comes first, is an audit failure.
    pub spool_write_timeout: units::Duration,
    /// The file of the read-back ledger, which holds the request id, the
    /// retention period and the security labels of each access record
    /// delivered, and nothing else; required outside development, and kept
    /// in memory without one.
    pub ledger_file: Option<PathBuf>,
    /// How often the gateway reads its access records back from the
    /// repository with ITI-81, 1 h by default.
    pub read_back_every: units::Duration,
    /// How long after it was written an access record is first read back,
    /// 15 min by default.
    pub read_back_settle: units::Duration,
}

impl Default for FeedRepository {
    fn default() -> Self {
        Self {
            endpoint: EndpointSection {
                timeout: units::Duration::from_secs(5),
                retry: RetrySection {
                    max_backoff: units::Duration::from_mins(1),
                    ..RetrySection::default()
                },
                ..EndpointSection::default()
            },
            hostname: String::new(),
            source_id: None,
            enterprise_site: None,
            spool_dir: None,
            spool_max_size: units::ByteSize::from_mib(64),
            spool_max_events: 100_000,
            // NOTE: no specification governs this: our own design; a durable write waits out
            // other writers' syncs under load (#1812), so it may take a node's answer time.
            spool_write_timeout: units::Duration::from_secs(10),
            // NOTE: no specification governs this: our own design; an hourly search finds a
            // record a repository lost within the hour, at one paged search per round.
            ledger_file: None,
            read_back_every: units::Duration::from_mins(60),
            read_back_settle: units::Duration::from_mins(15),
        }
    }
}

/// `[audit]`, resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditSettings {
    /// Where the records go.
    pub destination: AuditDestination,
    /// The repository, under [`AuditDestination::Repository`].
    pub repository: Option<FeedRepositorySettings>,
}

impl Default for AuditSettings {
    fn default() -> Self {
        Self {
            destination: AuditDestination::Off,
            repository: None,
        }
    }
}

/// `[audit.repository]`, with every value checked and its TLS read once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedRepositorySettings {
    /// The repository's FHIR base, read from `endpoint`.
    pub url: Url,
    /// Whether the base is plain `http`, which development alone admits.
    pub cleartext: bool,
    /// The gateway as each record names it.
    pub observer: Observer,
    /// The spool directory, or `None` for a spool in memory.
    pub spool_dir: Option<PathBuf>,
    /// The spool's bounds.
    pub bounds: Bounds,
    /// How the repository is reached, as `ferrohealth-smart`'s outbound
    /// client reads it.
    pub endpoint: EndpointSection,
    /// How the gateway reads its access records back from the repository.
    pub read_back: ReadBackSettings,
}

/// How the gateway reads its access records back from the repository,
/// `ledger_file`, `read_back_every` and `read_back_settle` of
/// `[audit.repository]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadBackSettings {
    /// The ledger file, or `None` for a ledger in memory.
    pub ledger_file: Option<PathBuf>,
    /// The time between two read-backs.
    pub every: std::time::Duration,
    /// How long after it was written a record is first read back.
    pub settle: std::time::Duration,
}

/// The key of the table.
const KEY: &str = "audit";

/// Resolves `[audit]` under the configuration `config`.
///
/// # Errors
///
/// [`Error::Missing`] for no `destination` outside development while a
/// registry or a binding section that records here is configured, for no `[audit.repository]`
/// under `repository`, and for no `url`, `hostname` or, outside
/// development, `spool_dir` or `ledger_file`; [`AccessLogFault::FeedAuditOff`] for `off` outside
/// development; [`AccessLogFault::AccessAuditLog`] for `log` outside development
/// while a registry is configured; [`AccessLogFault::FeedAuditRepositoryUnused`] for a repository under
/// another destination; [`Error::Url`] for a `url` that does not parse;
/// [`Error::Zero`] for a zero bound or timeout; and the errors of a secret or
/// a file that cannot be read.
pub(crate) fn resolve(config: &Config) -> Result<AuditSettings, Error> {
    let profile = config.profile;
    let table = &config.audit;
    #[cfg(feature = "binding-ihe")]
    let audited = config.registry.configured() || crate::config::ihe::audits(config);
    #[cfg(not(feature = "binding-ihe"))]
    let audited = config.registry.configured();
    // NOTE: PIXm §2:3.83.5.1, PDQm §2:3.78.5.1, mCSD §2:3.90.5.1, PMIR §2:3.93.5.1 and
    // Regulation (EU) 2025/327 Annex II 3.2 have every exchange and access recorded.
    let destination = match table.destination {
        Some(AuditDestination::Off) if profile != Profile::Development => {
            return Err(Error::AccessLog(AccessLogFault::FeedAuditOff {
                key: format!("{KEY}.destination"),
            }));
        }
        Some(destination) => destination,
        None if audited && profile != Profile::Development => {
            return Err(Error::Missing {
                key: format!("{KEY}.destination"),
            });
        }
        None => AuditDestination::Off,
    };
    let repository = match (destination, &table.repository) {
        (AuditDestination::Repository, Some(repository)) => {
            Some(resolve_repository(profile, repository)?)
        }
        (AuditDestination::Repository, None) => {
            return Err(Error::Missing {
                key: format!("{KEY}.repository"),
            });
        }
        (_, Some(_)) => return Err(Error::AccessLog(AccessLogFault::FeedAuditRepositoryUnused)),
        (_, None) => None,
    };
    // NOTE: Regulation (EU) 2025/327 Annex II 3.2 has the access log name who accessed and
    // whose data, which `log` never names (§5.4, N33), so a registry needs `repository`.
    if destination == AuditDestination::Log
        && config.registry.configured()
        && profile != Profile::Development
    {
        return Err(Error::AccessLog(AccessLogFault::AccessAuditLog {
            key: format!("{KEY}.destination"),
        }));
    }
    Ok(AuditSettings {
        destination,
        repository,
    })
}

/// Resolves `[audit.repository]` under `profile`.
fn resolve_repository(
    profile: Profile,
    table: &FeedRepository,
) -> Result<FeedRepositorySettings, Error> {
    let key = |field: &str| format!("{KEY}.repository.{field}");
    if table.hostname.is_empty() {
        return Err(Error::Missing {
            key: key("hostname"),
        });
    }
    let url = crate::config::endpoint::checked(&key("endpoint"), &table.endpoint)?;
    for (field, unset) in [
        ("spool_dir", table.spool_dir.is_none()),
        ("ledger_file", table.ledger_file.is_none()),
    ] {
        if unset && profile != Profile::Development {
            return Err(Error::Missing { key: key(field) });
        }
    }
    for (field, zero) in [
        ("read_back_every", table.read_back_every.is_zero()),
        ("read_back_settle", table.read_back_settle.is_zero()),
        ("spool_max_size", table.spool_max_size.is_zero()),
        ("spool_max_events", table.spool_max_events == 0),
        ("spool_write_timeout", table.spool_write_timeout.is_zero()),
        (
            "endpoint.retry.max_backoff",
            table.endpoint.retry.max_backoff.is_zero(),
        ),
    ] {
        if zero {
            return Err(Error::Zero { key: key(field) });
        }
    }
    // NOTE: no specification governs this: our own design; the TLS is read at load, so a
    // file that cannot be read stops `config check` before the trail is started.
    ferrohealth_smart::config::ServerTls
        .build(&key("endpoint.tls"), &table.endpoint.tls, &[])
        .map_err(|source| Error::Smart {
            section: key("endpoint"),
            source: Box::new(ferrohealth_smart::config::ConfigError::TlsBuild {
                key: String::from("audit.repository.endpoint.tls"),
                source,
            }),
        })?;
    Ok(FeedRepositorySettings {
        cleartext: url.scheme() != "https",
        url,
        observer: Observer {
            source_id: table
                .source_id
                .clone()
                .unwrap_or_else(|| table.hostname.clone()),
            site: table.enterprise_site.clone(),
            host: NetworkAddress::host(&table.hostname),
            source_types: Vec::new(),
        },
        spool_dir: table.spool_dir.clone(),
        bounds: Bounds {
            max_messages: table.spool_max_events,
            max_bytes: table.spool_max_size.bytes(),
            write_timeout: table.spool_write_timeout.get(),
        },
        endpoint: table.endpoint.clone(),
        read_back: ReadBackSettings {
            ledger_file: table.ledger_file.clone(),
            every: table.read_back_every.get(),
            settle: table.read_back_settle.get(),
        },
    })
}

/// Holds the repository `settings` send to to the transport policy, and
/// returns it when it is reached in cleartext under the development profile.
///
/// # Errors
///
/// The [`CleartextError`] of a repository the policy refuses.
pub fn sites(settings: &Settings) -> Result<Vec<ProtectedSite>, CleartextError> {
    let Some(repository) = &settings.audit.repository else {
        return Ok(Vec::new());
    };
    Ok(transport::protected_payload(
        settings.profile,
        repository.url.as_str(),
        ProtectedSite {
            url_key: String::from("audit.repository.endpoint.url"),
            payload: String::from(
                "the access records and the IHE transactions' audit records, which name the patient",
            ),
            requires: transport::Encryption::Https,
        },
    )?
    .into_iter()
    .collect())
}
