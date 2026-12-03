// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The audit trail every build carries, `[audit]`.
//!
//! It holds the BALP `AuditEvent` recorder the access log stores each access
//! record through (Regulation (EU) 2025/327 Annex II 3.2), and the spools
//! the recorders deliver from.
//!
//! The access record is due from every deployment whatever its regional
//! binding, so the `[audit]` table, its FHIR Feed trail to an ATNA Audit
//! Record Repository (BALP §1:52.1.1.1) and the log target are built here,
//! with no binding. The IHE binding records its own transactions through the
//! same `[audit]` recorder, and its XCPD localizer starts a syslog trail of
//! its own over [`started`].
//!
//! One recorder runs per spool for the life of the process (ITI TF-2
//! §3.20.4.1.1). A registry reload builds a new federation over the same
//! repositories, and a change to either takes a restart, so one forwarder
//! drains each spool, in order, whatever the reloads. The trails are kept
//! here, keyed by their spool, and the metrics read their depth. The FHIR
//! Feed trail runs with the [`read_back`] of what it delivered. No
//! specification governs where the code lives: our own design.

pub mod metrics;
pub mod read_back;

use std::any::Any;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use ehds_logging::balp::BalpSink;
use ehds_logging::sink::AccessSink;
use ferrofed_identity::ihe::audit::balp::{FeedAudit, LogFeedAudit};
use ferrofed_operator_api::health::{Indication, Observed};
use ferrohealth_server::tls_client::TlsClientError;
use ferrohealth_smart::client::outbound::{OutboundClient, OutboundError, SendError};
use ferrohealth_smart::config::ServerTls;
use http::Method;
use http::header::CONTENT_TYPE;
use ihe_atna::atna::feed::{
    FeedAnswer, FeedClient, FeedConfigError, FeedRepository, FeedSendError,
};
use ihe_atna::atna::forwarder::{Forwarder, Status};
use ihe_atna::atna::repository::RepositoryError;
use ihe_atna::atna::spool::{Bounds, Content, Spool, SpoolError};
use ihe_atna::balp::{AuditRecorder, NetworkAddress};

use crate::config::audit::{AuditDestination, AuditSettings, FeedRepositorySettings};
use crate::config::settings::Settings;
use crate::health::dependencies::Indicator;

use read_back::ledger::{Ledger, LedgerError, Noting};
use read_back::{ReadBack, ReadBackIndicator};

/// Returns what an audit forwarder's `status` says of its repository.
///
/// It is [`Observed::Degraded`] while the forwarder retries a failed
/// delivery, while messages wait in the spool, and while any sits in
/// quarantine; [`Observed::Unknown`] before anything was sent; and
/// [`Observed::Up`] otherwise.
#[must_use]
pub fn observed(status: &Status) -> Observed {
    if !status.reachable || status.depth.messages > 0 {
        Observed::Degraded
    } else if status.delivered == 0 {
        Observed::Unknown
    } else {
        Observed::Up
    }
}

/// A recorder that delivers from a spool: the FHIR Feed trail here, and a
/// binding's own, such as the IHE binding's ITI-55 syslog trail.
pub trait Forwarding: Send + Sync + 'static {
    /// Starts delivering the spooled records on the running Tokio runtime,
    /// unless a delivery runs already.
    fn start(&self);

    /// What the spool holds and how the deliveries went.
    fn status(&self) -> Status;

    /// Stops delivering, closing the repository connection, and returns
    /// once the delivery has ended.
    fn stop(&self) -> Stopping<'_>;

    /// How the read-back of what it delivered went, for a trail that reads
    /// back.
    fn read_back(&self) -> Option<read_back::Status> {
        None
    }
}

/// The stop of one trail, which completes once its delivery has ended.
pub type Stopping<'a> = Pin<Box<dyn Future<Output = ()> + Send + 'a>>;

impl Forwarding for FeedAudit {
    fn start(&self) {
        self.delivery().start();
    }

    fn stop(&self) -> Stopping<'_> {
        Box::pin(self.delivery().stop())
    }

    fn status(&self) -> Status {
        self.delivery().status()
    }
}

/// The FHIR Feed trail of `[audit.repository]` and the read-back of the
/// access records it delivers.
#[derive(Debug)]
pub struct RepositoryTrail {
    /// The FHIR Feed recorder.
    pub feed: Arc<FeedAudit>,
    /// The read-back of what it delivers.
    pub read_back: Arc<ReadBack>,
}

impl Forwarding for RepositoryTrail {
    fn start(&self) {
        self.feed.delivery().start();
        self.read_back.start();
    }

    fn stop(&self) -> Stopping<'_> {
        Box::pin(async {
            self.read_back.stop().await;
            self.feed.delivery().stop().await;
        })
    }

    fn status(&self) -> Status {
        self.feed.delivery().status()
    }

    fn read_back(&self) -> Option<read_back::Status> {
        Some(self.read_back.status())
    }
}

/// The FHIR Feed trail of `[audit]`, indicated as `audit_feed`.
#[derive(Debug)]
pub struct FeedTrail(pub Arc<FeedAudit>);

impl Indicator for FeedTrail {
    fn indicate(&self) -> Vec<(&'static str, Indication)> {
        vec![("audit_feed", Indication::State(observed(&self.0.status())))]
    }
}

/// One running trail: the settings it was started over and its recorder.
struct Started<S, R> {
    settings: S,
    recorder: Arc<R>,
}

/// A running trail of any kind, as the process keeps it.
trait Running: Send {
    /// What its spool holds and how its deliveries went.
    fn status(&self) -> Status;

    /// The trail, to read back as the kind it was started as.
    fn as_any(&self) -> &dyn Any;

    /// How its read-back went ([`Forwarding::read_back`]).
    fn read_back(&self) -> Option<read_back::Status>;

    /// Stops its delivery ([`Forwarding::stop`]).
    fn stop(&self) -> Stopping<'_>;
}

impl<S: Send + 'static, R: Forwarding> Running for Started<S, R> {
    fn status(&self) -> Status {
        self.recorder.status()
    }

    fn stop(&self) -> Stopping<'_> {
        self.recorder.stop()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn read_back(&self) -> Option<read_back::Status> {
        self.recorder.read_back()
    }
}

/// Every trail the process started, by its spool.
static TRAILS: LazyLock<Mutex<BTreeMap<String, Box<dyn Running>>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));

thread_local! {
    /// The spools a `config check` on this thread built a trail over, while
    /// one runs ([`Checking`]).
    static CHECKED: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
}

/// A `config check` running on the calling thread.
///
/// While it is held, a trail over a spool directory checks the directory in
/// place ([`Spool::inspect`]) and holds its messages in memory, creating and
/// writing nothing, and starts no forwarder. The trails it built are
/// forgotten when it drops, so a later build opens the spool itself. No
/// specification governs this: our own design.
#[derive(Debug)]
pub struct Checking {
    // NOTE: no specification governs this: our own design; the scope is the
    // calling thread's, so the guard stays on it.
    thread: PhantomData<*const ()>,
}

impl Checking {
    /// Enters the check on the calling thread.
    #[must_use]
    pub fn enter() -> Self {
        CHECKED.with_borrow_mut(|checked| {
            checked.get_or_insert_with(Vec::new);
        });
        Self {
            thread: PhantomData,
        }
    }
}

impl Drop for Checking {
    fn drop(&mut self) {
        let built = CHECKED.with_borrow_mut(Option::take).unwrap_or_default();
        let mut trails = TRAILS.lock().unwrap_or_else(PoisonError::into_inner);
        for key in built {
            trails.remove(&key);
        }
    }
}

/// Whether a `config check` runs on the calling thread.
fn checking() -> bool {
    CHECKED.with_borrow(Option::is_some)
}

/// The spool of a trail at `directory`, which `key` names, or in memory
/// without one: opened, or, while a check runs, checked in place and held in
/// memory.
///
/// # Errors
///
/// [`AuditTrailError::Spool`] for a directory that cannot be used.
pub fn spool(
    key: &'static str,
    directory: Option<&Path>,
    bounds: Bounds,
    content: Content,
) -> Result<Spool, AuditTrailError> {
    let refused = |source| AuditTrailError::Spool { key, source };
    match directory {
        Some(directory) if checking() => {
            Spool::inspect(directory).map_err(refused)?;
            Ok(Spool::in_memory(bounds))
        }
        Some(directory) => Spool::open_for(directory, bounds, content).map_err(refused),
        None => Ok(Spool::in_memory(bounds)),
    }
}

/// The trail over the spool `key` names, started over `settings`: the one
/// already running there, or the one `build` makes, started when a Tokio
/// runtime is running.
///
/// # Errors
///
/// The [`AuditTrailError`] of `build`, and [`AuditTrailError::InUse`] for a
/// spool another configuration, or another kind of trail, already sends
/// through.
pub fn started<S, R>(
    key: String,
    settings: &S,
    build: impl FnOnce() -> Result<R, AuditTrailError>,
) -> Result<Arc<R>, AuditTrailError>
where
    S: Clone + PartialEq + Send + 'static,
    R: Forwarding,
{
    let mut trails = TRAILS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(running) = trails.get(&key) {
        return match running.as_any().downcast_ref::<Started<S, R>>() {
            Some(started) if started.settings == *settings => {
                if !checking() {
                    started.recorder.start();
                }
                Ok(Arc::clone(&started.recorder))
            }
            _ => Err(AuditTrailError::InUse { spool: key }),
        };
    }
    let recorder = Arc::new(build()?);
    if checking() {
        CHECKED.with_borrow_mut(|checked| {
            if let Some(built) = checked {
                built.push(key.clone());
            }
        });
    } else {
        recorder.start();
    }
    trails.insert(
        key,
        Box::new(Started {
            settings: settings.clone(),
            recorder: Arc::clone(&recorder),
        }),
    );
    Ok(recorder)
}

/// Stops every trail the process started, within `budget`, and forgets
/// them, so a gateway started again in this process opens its spools anew.
///
/// Each forwarder finishes the message it is writing, closes its repository
/// connection with a TLS `close_notify` and returns: a syslog connection
/// dropped with the repository's session tickets unread is reset, and the
/// frames written last are lost with it (RFC 5425 §4.4; ITI TF-2
/// §3.20.4.1.1 has a sender keep a message until it is delivered). A message
/// not yet written stays in its spool. Returns whether every trail stopped
/// within `budget`. No specification governs when the gateway stops its
/// trails: our own design, on its drain.
pub async fn stop_trails(budget: std::time::Duration) -> bool {
    let trails = std::mem::take(&mut *TRAILS.lock().unwrap_or_else(PoisonError::into_inner));
    tokio::time::timeout(budget, async {
        for trail in trails.values() {
            trail.stop().await;
        }
    })
    .await
    .is_ok()
}

/// Why a trail could not be started.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum AuditTrailError {
    /// The repository address or its TLS settings were refused.
    #[error("the audit repository cannot be reached as configured")]
    Repository(#[source] RepositoryError),
    /// The repository's TLS material was refused by the platform verifier
    /// or by rustls.
    #[error("the audit repository's TLS material cannot be used")]
    Tls(#[source] TlsClientError),
    /// The outbound client of `[audit.repository.endpoint]` cannot be
    /// built.
    #[error("the audit repository's outbound client cannot be built")]
    Outbound(#[source] OutboundError),
    /// The FHIR Feed repository was refused.
    #[error("the audit repository cannot be reached as configured")]
    Feed(#[source] FeedConfigError),
    /// The spool could not be opened, or, in a check, would not open.
    #[error("{key} names an audit spool that cannot be used")]
    Spool {
        /// The key that names the spool directory.
        key: &'static str,
        /// Why the spool cannot be used.
        #[source]
        source: SpoolError,
    },
    /// `destination = "repository"` names no `[audit.repository]`.
    #[error("audit.destination = \"repository\" needs [audit.repository]")]
    NoRepository,
    /// The read-back ledger could not be opened.
    #[error("{key} names an audit read-back ledger that cannot be used")]
    Ledger {
        /// The key that names the ledger file.
        key: &'static str,
        /// Why the ledger cannot be used.
        #[source]
        source: LedgerError,
    },
    /// Another configuration already sends through this spool.
    #[error(
        "the audit spool {spool} is in use by another audit repository configuration; a change to it takes a restart"
    )]
    InUse {
        /// The spool, as its key names it.
        spool: String,
    },
}

/// The FHIR Feed's client: the gateway's own outbound client of
/// `[audit.repository.endpoint]`, with its TLS, timeouts, credential and
/// retries (no specification governs the seam: `ihe-atna`'s design).
struct Feed(OutboundClient);

#[async_trait::async_trait]
impl FeedClient for Feed {
    fn authorizes(&self) -> bool {
        self.0.authorization().is_some()
    }

    async fn post(
        &self,
        url: &url::Url,
        content_type: &'static str,
        body: &[u8],
    ) -> Result<FeedAnswer, FeedSendError> {
        let answer = self
            .0
            .send(&Method::POST, url, |request| {
                request
                    .header(CONTENT_TYPE, content_type)
                    .body(body.to_vec())
            })
            .await
            .map_err(|error| match error {
                SendError::Transport(error) => {
                    FeedSendError::Transport(Box::new(error.without_url()))
                }
                other => FeedSendError::Credentials(Box::new(other)),
            })?;
        let status = answer.status();
        let headers = answer.headers().clone();
        let body = answer
            .bytes()
            .await
            .map_err(|error| FeedSendError::Transport(Box::new(error.without_url())))?;
        Ok(FeedAnswer::new(status, &headers, body.to_vec()))
    }
}

/// The FHIR Feed trail `settings` describe, with its read-back: the one
/// already running over the same spool, or a new one, started when a Tokio
/// runtime is running.
///
/// # Errors
///
/// An [`AuditTrailError`] for a repository, spool or ledger that cannot be
/// used, and for a spool another configuration already sends through.
pub fn feed_trail(
    settings: &FeedRepositorySettings,
) -> Result<Arc<RepositoryTrail>, AuditTrailError> {
    let key = settings.spool_dir.as_ref().map_or_else(
        || format!("memory:{}", settings.url),
        |directory| directory.display().to_string(),
    );
    started(key, settings, || {
        let client =
            OutboundClient::build(&settings.endpoint, "audit.repository.endpoint", &ServerTls)
                .map_err(AuditTrailError::Outbound)?;
        let base = client.url().clone();
        let between_rounds = std::time::Duration::from(client.retry().max_backoff);
        let searching = client.clone();
        let client: Arc<dyn FeedClient> = Arc::new(Feed(client));
        let repository = if settings.cleartext {
            FeedRepository::cleartext(&base, client, between_rounds)
        } else {
            FeedRepository::new(&base, client, between_rounds)
        }
        .map_err(AuditTrailError::Feed)?;
        let spool = spool(
            "audit.repository.spool_dir",
            settings.spool_dir.as_deref(),
            settings.bounds,
            Content::AuditEvents,
        )?;
        let ledger = Arc::new(ledger(settings.read_back.ledger_file.as_deref())?);
        let feed = Arc::new(
            FeedAudit::new(
                Forwarder::fhir_feed(spool, repository),
                settings.observer.clone(),
            )
            .noting(Arc::new(Noting(Arc::clone(&ledger)))),
        );
        let read_back = Arc::new(ReadBack::new(
            ledger,
            Arc::clone(&feed),
            searching,
            base,
            settings.read_back.clone(),
        ));
        Ok(RepositoryTrail { feed, read_back })
    })
}

/// The read-back ledger at `file`, or in memory without one: opened, or,
/// while a check runs, its directory checked and the ledger held in memory.
///
/// # Errors
///
/// [`AuditTrailError::Ledger`] for a file that cannot be used.
fn ledger(file: Option<&Path>) -> Result<Ledger, AuditTrailError> {
    let refused = |source| AuditTrailError::Ledger {
        key: "audit.repository.ledger_file",
        source,
    };
    match file {
        Some(file) if checking() => {
            let directory = file.parent().filter(|it| !it.as_os_str().is_empty());
            if directory.is_some_and(|directory| !directory.is_dir()) {
                return Err(refused(LedgerError::Backend(Box::new(
                    std::io::Error::new(
                        std::io::ErrorKind::NotFound,
                        "the ledger file's directory does not exist",
                    ),
                ))));
            }
            Ledger::open(None).map_err(refused)
        }
        file => Ledger::open(file).map_err(refused),
    }
}

/// The recorder of the BALP records `settings` describe, the access records
/// and the IHE binding's transactions alike: the FHIR Feed trail, the audit
/// log target, or `None` when the records are off.
///
/// # Errors
///
/// The [`AuditTrailError`] of a trail that cannot start.
pub fn recorder(
    settings: &AuditSettings,
) -> Result<Option<Arc<dyn AuditRecorder>>, AuditTrailError> {
    Ok(match (settings.destination, &settings.repository) {
        (AuditDestination::Repository, Some(repository)) => {
            let feed: Arc<FeedAudit> = Arc::clone(&feed_trail(repository)?.feed);
            let trail: Arc<dyn AuditRecorder> = feed;
            Some(trail)
        }
        (AuditDestination::Log, _) => Some(Arc::new(LogFeedAudit)),
        (AuditDestination::Repository, None) => return Err(AuditTrailError::NoRepository),
        (AuditDestination::Off, _) => None,
    })
}

/// The sink the access log stores its records through, a BALP `AuditEvent`
/// for each, when `settings` send the records anywhere (Regulation (EU)
/// 2025/327 Annex II 3.2).
///
/// # Errors
///
/// The [`AuditTrailError`] of a trail that cannot start.
pub fn access_sink(settings: &Settings) -> Result<Option<Arc<dyn AccessSink>>, AuditTrailError> {
    Ok(
        recorder(&settings.audit)?.map(|recorder| -> Arc<dyn AccessSink> {
            Arc::new(BalpSink::new(
                recorder,
                NetworkAddress::uri(&gateway(settings)),
            ))
        }),
    )
}

/// The health indicator of the FHIR Feed trail `settings` send to, when the
/// records go to a repository.
///
/// # Errors
///
/// The [`AuditTrailError`] of a trail that cannot start.
pub fn indicators(settings: &AuditSettings) -> Result<Vec<Arc<dyn Indicator>>, AuditTrailError> {
    Ok(match (settings.destination, &settings.repository) {
        (AuditDestination::Repository, Some(repository)) => {
            let trail = feed_trail(repository)?;
            let feed: Arc<dyn Indicator> = Arc::new(FeedTrail(Arc::clone(&trail.feed)));
            let read_back: Arc<dyn Indicator> =
                Arc::new(ReadBackIndicator(Arc::clone(&trail.read_back)));
            vec![feed, read_back]
        }
        _ => Vec::new(),
    })
}

/// Whether the records `settings` send to a repository wait in a spool held
/// in memory, which a restart loses.
#[must_use]
pub fn spools_in_memory(settings: &AuditSettings) -> bool {
    settings
        .repository
        .as_ref()
        .is_some_and(|repository| repository.spool_dir.is_none())
}

/// The status of every trail the process started, in spool order.
#[must_use]
pub fn statuses() -> Vec<Status> {
    TRAILS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .values()
        .map(|trail| trail.status())
        .collect()
}

/// How the read-back of every trail that reads back went, in spool order.
#[must_use]
pub fn read_backs() -> Vec<read_back::Status> {
    TRAILS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .values()
        .filter_map(|trail| trail.read_back())
        .collect()
}

/// The URL the access records name the gateway by: the audience the first
/// trusted issuer's tokens name it by, when that is a URL, and its listen
/// address otherwise.
#[expect(
    clippy::expect_used,
    reason = "a socket address is an IP address, bracketed when IPv6, and a port, which always forms an http URL"
)]
fn gateway(settings: &Settings) -> url::Url {
    settings
        .server
        .auth
        .issuers
        .first()
        .and_then(|issuer| issuer.verification.audience().first())
        // NOTE: RFC 7519 §4.1.3: an audience is any string, so one that is no URL is
        // legitimately not one, and the listen address names the gateway instead.
        .and_then(|audience| url::Url::parse(audience).ok())
        .unwrap_or_else(|| {
            url::Url::parse(&format!("http://{}/", settings.server.listen))
                .expect("a socket address should form an http URL")
        })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use ihe_atna::atna::forwarder::{Forwarder, Status};
    use ihe_atna::atna::repository::{Repository, Timeouts};
    use ihe_atna::atna::spool::{Bounds, Spool};
    use url::Url;

    use super::{Forwarding, Stopping, TRAILS, started, stop_trails};

    /// A trail that counts its stop, over a forwarder that is never run.
    struct Counted {
        forwarder: Arc<Forwarder>,
        stopped: Arc<AtomicBool>,
    }

    impl Forwarding for Counted {
        fn start(&self) {}

        fn status(&self) -> Status {
            self.forwarder.status()
        }

        fn stop(&self) -> Stopping<'_> {
            Box::pin(async {
                self.stopped.store(true, Ordering::SeqCst);
            })
        }
    }

    #[tokio::test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "a test asserts, and returns its setup errors"
    )]
    async fn the_drain_stops_every_trail_and_forgets_it() -> Result<(), Box<dyn std::error::Error>>
    {
        let repository = Repository::unencrypted_for_development(
            &Url::parse("tcp://127.0.0.1:9")?,
            Timeouts {
                connect: Duration::from_secs(1),
                send: Duration::from_secs(1),
            },
        )?;
        let bounds = Bounds {
            max_messages: 4,
            max_bytes: 1 << 16,
            write_timeout: Duration::from_secs(1),
        };
        let stopped = Arc::new(AtomicBool::new(false));
        let key = String::from("memory:the-drain-stops-every-trail");
        let _trail = started(key.clone(), &(), || {
            Ok(Counted {
                forwarder: Forwarder::new(
                    Spool::in_memory(bounds),
                    repository,
                    Duration::from_secs(1),
                ),
                stopped: Arc::clone(&stopped),
            })
        })?;

        assert!(
            stop_trails(Duration::from_secs(5)).await,
            "within the budget"
        );
        assert!(stopped.load(Ordering::SeqCst), "the trail was stopped");
        assert!(
            !TRAILS
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .contains_key(&key),
            "a gateway started again opens its spool anew"
        );
        Ok(())
    }
}
