// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! Connections to a PostgreSQL database, each on a thread of its own with a
//! runtime of its own, reopened when they close.
//!
//! A store is called where a thread may block (`Connection::call`) and
//! from a request's task (`Connection::call_async`); either way the call
//! is sent to one of the connections' threads, which take the calls from one
//! queue in turn, the shape of the Rust book's thread pool
//! (<https://doc.rust-lang.org/book/ch21-02-multithreaded.html>). Each time a
//! connection opens it runs the store's `prepare` before any statement. The
//! client is `tokio-postgres` over rustls. No specification governs this:
//! our own design.

use std::num::NonZeroUsize;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use ferrohealth_secret::secret_url::SecretUrl;
use rustls::ClientConfig;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject;
use rustls_platform_verifier::BuilderVerifierExt;
use tokio::runtime::Runtime;
use tokio_postgres::{Client, Config};
use tokio_postgres_rustls::MakeRustlsConnect;

use ferrofed_registry::definition::store::StoreError;

use crate::config::postgres::{ConnectionString, RootCert, read_pem};

/// How long a connection, or one statement, may take, where the store sets
/// no budget of its own.
// NOTE: no specification governs this: our own design; a store that does not
// answer fails the one request loudly rather than holding a blocking thread.
pub const BUDGET: Duration = Duration::from_secs(10);

/// The target of the trace event every store call sends from the caller's
/// task, which the hot-path budget counts per request (#2003).
pub const CALL_TARGET: &str = "ferrofed_server::store::call";

/// How many calls may wait for each connection before the next is refused
/// as busy.
// NOTE: no specification governs this: our own design; a call waits at most one budget in the
// queue, so the bound only keeps a slow database from holding calls without limit.
pub const QUEUED_PER_CONNECTION: usize = 64;

/// What a blocking caller waits beyond the queue and the statement, for the
/// thread that runs them to hand the answer back.
const HANDOVER: Duration = Duration::from_secs(1);

/// A failure of a connection's own, beside the client's errors.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ConnectionError {
    /// The connection string does not parse.
    ///
    /// The parser's message is not kept: it may quote a character of the
    /// string, which holds a password.
    #[error("the PostgreSQL connection string does not parse")]
    Unparsable,
    /// The CA certificates `sslrootcert` names do not read as PEM.
    #[error("the CA certificates the sslrootcert of the PostgreSQL connection names do not read")]
    Ca,
    /// Every thread of the connections has stopped, so nothing reaches the
    /// database.
    #[error("the PostgreSQL store's threads have stopped")]
    Stopped,
    /// The database did not answer within the budget.
    #[error("the PostgreSQL database did not answer within {}s", .0.as_secs())]
    Timeout(Duration),
    /// Every connection is busy and the queue of calls waiting for one is
    /// full.
    #[error("the PostgreSQL store's connections are busy and its queue is full")]
    Busy,
    /// The call waited for a connection longer than the budget, so it was
    /// dropped before it ran.
    #[error("the call waited more than {}s for a PostgreSQL store connection and did not run", .0.as_secs())]
    Queued(Duration),
}

/// One call into a connection's thread, which sends its own answer.
type Job = Box<dyn FnOnce(&mut Worker) + Send>;

/// One statement's future, borrowing the connection it runs on.
pub(crate) type Statement<'a, T> =
    std::pin::Pin<Box<dyn Future<Output = Result<T, StoreError>> + 'a>>;

/// What a caller runs on a connection: one statement's future, borrowing
/// the client.
pub(crate) trait Work<T>:
    for<'c> FnOnce(&'c Client) -> Statement<'c, T> + Send + 'static
{
}

impl<T, W> Work<T> for W where W: for<'c> FnOnce(&'c Client) -> Statement<'c, T> + Send + 'static {}

/// What a connection runs each time it connects, before any statement: the
/// schema created when absent and its layout migrated.
pub(crate) type Prepare = for<'c> fn(&'c mut Client) -> Statement<'c, ()>;

/// Where the connections go: the database, the TLS they reach it over, and
/// the budget of each statement.
#[derive(Clone)]
pub(crate) struct Target {
    config: Config,
    tls: MakeRustlsConnect,
    budget: Duration,
}

impl Target {
    /// The database `url` names, its certificate chain verified by the PEM
    /// CA certificates the file `sslrootcert` names or, when it is `system`
    /// or unset, by the platform's roots, and its host name verified.
    ///
    /// # Errors
    ///
    /// [`StoreError::Backend`] when `url` does not parse, the `sslrootcert`
    /// file holds no certificate that reads, or the TLS setup fails.
    pub(crate) fn new(url: &SecretUrl, budget: Duration) -> Result<Self, StoreError> {
        let connection =
            ConnectionString::parse(url).map_err(|_unread| backend(ConnectionError::Unparsable))?;
        let ca = match connection.root_cert() {
            Some(RootCert::File(path)) => {
                Some(read_pem(path).ok_or_else(|| backend(ConnectionError::Ca))?)
            }
            Some(RootCert::System) | None => None,
        };
        let mut config = connection.driver().clone();
        session(&mut config, budget);
        Ok(Self {
            config,
            tls: MakeRustlsConnect::new(client_config(ca.as_deref())?),
            budget,
        })
    }
}

/// The name each connection gives the server, which `pg_stat_activity`
/// shows (PostgreSQL 19 `application_name`).
pub(crate) const APPLICATION_NAME: &str = "ferrofed";

/// Sets on `config` the session settings every connection runs under: its
/// name, and `budget` as the server's own statement, lock and idle
/// transaction timeouts, so a statement the client stopped waiting for
/// stops on the server too and holds no lock past the budget.
///
/// The settings follow any `options` the connection string names, so they
/// take precedence (PostgreSQL 19 libpq `options`, a later `-c` overriding an
/// earlier one).
fn session(config: &mut Config, budget: Duration) {
    // NOTE: PostgreSQL 19 runtime-config-client, Statement Behavior: statement_timeout, lock_timeout
    // and idle_in_transaction_session_timeout take milliseconds when no unit is given.
    let millis = budget.as_millis();
    let ours = format!(
        "-c statement_timeout={millis} -c lock_timeout={millis} \
         -c idle_in_transaction_session_timeout={millis}"
    );
    let options = match config.get_options() {
        Some(theirs) if !theirs.trim().is_empty() => format!("{theirs} {ours}"),
        _ => ours,
    };
    config.options(options);
    config.application_name(APPLICATION_NAME);
}

/// Connections to a PostgreSQL database, each on a thread of its own.
#[derive(Debug, Clone)]
pub(crate) struct Connection {
    jobs: SyncSender<Job>,
    budget: Duration,
}

impl Connection {
    /// Connects once to the database `url` names on a thread named `name`,
    /// verifying its certificate as [`Target::new`] does, running `prepare`
    /// first.
    ///
    /// # Errors
    ///
    /// The errors of [`Connection::pool`].
    pub(crate) fn open(
        url: &SecretUrl,
        name: &'static str,
        prepare: Prepare,
    ) -> Result<Self, StoreError> {
        Self::pool(&Target::new(url, BUDGET)?, name, prepare, NonZeroUsize::MIN)
    }

    /// Opens `size` connections to `target`, each on a thread named `name`
    /// and each running `prepare` first, so a database that cannot be reached
    /// or prepared refuses the open.
    ///
    /// # Errors
    ///
    /// [`StoreError::Backend`] when a thread cannot be started, the database
    /// cannot be reached in time, or `prepare` fails.
    pub(crate) fn pool(
        target: &Target,
        name: &'static str,
        prepare: Prepare,
        size: NonZeroUsize,
    ) -> Result<Self, StoreError> {
        let (jobs, received) =
            mpsc::sync_channel::<Job>(size.get().saturating_mul(QUEUED_PER_CONNECTION));
        let received = Arc::new(Mutex::new(received));
        let (ready, opened) = mpsc::sync_channel(size.get());
        for _ in 0..size.get() {
            let (target, received, ready) = (target.clone(), Arc::clone(&received), ready.clone());
            thread::Builder::new()
                .name(String::from(name))
                .spawn(move || match Worker::start(target, prepare) {
                    Ok(mut worker) => {
                        if ready.send(Ok(())).is_ok() {
                            serve(&received, &mut worker);
                        }
                    }
                    Err(error) => {
                        if ready.send(Err(error)).is_err() {
                            tracing::debug!("a PostgreSQL store's opener stopped waiting");
                        }
                    }
                })
                .map_err(backend)?;
        }
        drop(ready);
        for _ in 0..size.get() {
            opened
                .recv()
                .map_err(|_stopped| backend(ConnectionError::Stopped))??;
        }
        Ok(Self {
            jobs,
            budget: target.budget,
        })
    }

    /// Runs `work` on a connection's thread and waits for its answer, no
    /// longer than the call may wait in the queue and run.
    ///
    /// # Errors
    ///
    /// [`StoreError::Backend`] when every thread has stopped, the queue is
    /// full, the call waited past its budget for a connection, the database
    /// does not answer in time, and every error `work` returns.
    pub(crate) fn call<T: Send + 'static>(&self, work: impl Work<T>) -> Result<T, StoreError> {
        let (reply, answer) = mpsc::sync_channel(1);
        self.send(job(
            work,
            self.deadline(),
            self.budget,
            Reply::Blocking(reply),
        ))?;
        // NOTE: no specification governs this: our own design; a call waits one budget in the
        // queue, then a reconnect and its statement take one budget each, so nothing it queued
        // can still run once the caller stops waiting.
        let waited = self.budget.saturating_mul(3).saturating_add(HANDOVER);
        answer.recv_timeout(waited).map_err(|error| match error {
            RecvTimeoutError::Timeout => backend(ConnectionError::Timeout(self.budget)),
            RecvTimeoutError::Disconnected => backend(ConnectionError::Stopped),
        })?
    }

    /// Runs `work` on a connection's thread and awaits its answer, without
    /// blocking the task's thread. A call whose task is dropped before a
    /// connection takes it never runs.
    ///
    /// # Errors
    ///
    /// The errors of [`Connection::call`].
    pub(crate) async fn call_async<T: Send + 'static>(
        &self,
        work: impl Work<T>,
    ) -> Result<T, StoreError> {
        let (reply, answer) = tokio::sync::oneshot::channel();
        self.send(job(
            work,
            self.deadline(),
            self.budget,
            Reply::Awaited(reply),
        ))?;
        answer
            .await
            .map_err(|_stopped| backend(ConnectionError::Stopped))?
    }

    /// The instant past which a call queued now no longer runs.
    fn deadline(&self) -> Option<Instant> {
        Instant::now().checked_add(self.budget)
    }

    /// Queues `job` for the next free connection, refused as busy when the
    /// queue is full.
    fn send(&self, job: Job) -> Result<(), StoreError> {
        tracing::trace!(target: CALL_TARGET, "a store call");
        self.jobs.try_send(job).map_err(|error| match error {
            TrySendError::Full(_) => backend(ConnectionError::Busy),
            TrySendError::Disconnected(_) => backend(ConnectionError::Stopped),
        })
    }
}

/// Where a call's answer goes: a blocked thread or an awaiting task.
enum Reply<T> {
    /// A thread waiting in [`Connection::call`].
    Blocking(SyncSender<Result<T, StoreError>>),
    /// A task awaiting [`Connection::call_async`].
    Awaited(tokio::sync::oneshot::Sender<Result<T, StoreError>>),
}

impl<T> Reply<T> {
    /// Whether the caller still waits; a blocked thread always does until
    /// its own deadline, which outlasts every call it queued.
    fn waits(&self) -> bool {
        match self {
            Self::Blocking(_) => true,
            Self::Awaited(sender) => !sender.is_closed(),
        }
    }

    /// Hands `answer` to the caller, returning whether it still waited.
    fn send(self, answer: Result<T, StoreError>) -> bool {
        match self {
            Self::Blocking(sender) => sender.send(answer).is_ok(),
            Self::Awaited(sender) => sender.send(answer).is_ok(),
        }
    }
}

/// The call that runs `work` on a connection and hands its answer to
/// `reply`, unless the caller stopped waiting or the call waited past
/// `deadline` in the queue, `budget` after it was queued; then it does not
/// run, so a write a caller gave up on is never made.
fn job<T: Send + 'static>(
    work: impl Work<T>,
    deadline: Option<Instant>,
    budget: Duration,
    reply: Reply<T>,
) -> Job {
    Box::new(move |worker: &mut Worker| {
        if !reply.waits() {
            tracing::debug!(
                "a PostgreSQL store call was dropped unrun: its caller stopped waiting"
            );
            return;
        }
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            if !reply.send(Err(backend(ConnectionError::Queued(budget)))) {
                tracing::debug!("a PostgreSQL store caller stopped waiting");
            }
            return;
        }
        if !reply.send(worker.run(work)) {
            tracing::debug!("a PostgreSQL store caller stopped waiting");
        }
    })
}

/// Runs the calls `received` hands this thread, one at a time, until every
/// [`Connection`] is dropped.
fn serve(received: &Mutex<Receiver<Job>>, worker: &mut Worker) {
    loop {
        let job = match received.lock() {
            Ok(queue) => queue.recv(),
            Err(_poisoned) => return,
        };
        match job {
            Ok(job) => job(worker),
            Err(_closed) => return,
        }
    }
}

/// A connection's thread: a runtime, and the connection it reopens when it
/// closes.
pub(crate) struct Worker {
    runtime: Runtime,
    target: Target,
    prepare: Prepare,
    client: Option<Client>,
}

impl Worker {
    /// Builds the runtime and connects once, so a store that cannot be
    /// reached refuses the start.
    fn start(target: Target, prepare: Prepare) -> Result<Self, StoreError> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(backend)?;
        let client = runtime.block_on(within(target.budget, connect(&target, prepare)))?;
        Ok(Self {
            runtime,
            target,
            prepare,
            client: Some(client),
        })
    }

    /// Runs `work` on an open connection, reconnecting first when the last
    /// one closed, and drops a connection that did not answer in time.
    fn run<T>(&mut self, work: impl FnOnce(&Client) -> Statement<'_, T>) -> Result<T, StoreError> {
        let budget = self.target.budget;
        let client = match self.client.take() {
            Some(client) if !client.is_closed() => client,
            Some(_) | None => self
                .runtime
                .block_on(within(budget, connect(&self.target, self.prepare)))?,
        };
        let answer = self.runtime.block_on(within(budget, work(&client)));
        let timed_out = matches!(
            &answer,
            Err(StoreError::Backend(error))
                if matches!(error.downcast_ref(), Some(ConnectionError::Timeout(_)))
        );
        if !timed_out {
            self.client = Some(client);
        }
        answer
    }
}

/// `future`, failed with [`ConnectionError::Timeout`] past `budget`.
async fn within<T>(
    budget: Duration,
    future: impl Future<Output = Result<T, StoreError>>,
) -> Result<T, StoreError> {
    tokio::time::timeout(budget, future)
        .await
        .map_err(|_elapsed| backend(ConnectionError::Timeout(budget)))?
}

/// Opens a connection to `target`, drives it on the thread's runtime, and
/// runs `prepare` on it.
async fn connect(target: &Target, prepare: Prepare) -> Result<Client, StoreError> {
    let (mut client, connection) = target
        .config
        .connect(target.tls.clone())
        .await
        .map_err(backend)?;
    tokio::spawn(async move {
        if let Err(error) = connection.await {
            tracing::warn!(error = %error, "a PostgreSQL store's connection closed");
        }
    });
    prepare(&mut client).await?;
    Ok(client)
}

/// The TLS client configuration: rustls over the family provider, whose key
/// exchange offers X25519MLKEM768 first, then X25519 (RFC 10024), verifying the server against the PEM
/// CA certificates `ca`, or the platform's roots when it is `None`.
fn client_config(ca: Option<&str>) -> Result<ClientConfig, StoreError> {
    let builder = ClientConfig::builder_with_provider(ferrohealth_server::tls::provider())
        .with_safe_default_protocol_versions()
        .map_err(backend)?;
    let config = match ca {
        Some(pem) => {
            let mut roots = rustls::RootCertStore::empty();
            for certificate in CertificateDer::pem_slice_iter(pem.as_bytes()) {
                let certificate = certificate.map_err(|_unread| backend(ConnectionError::Ca))?;
                roots.add(certificate).map_err(backend)?;
            }
            builder.with_root_certificates(roots).with_no_client_auth()
        }
        None => builder
            .with_platform_verifier()
            .map_err(backend)?
            .with_no_client_auth(),
    };
    Ok(config)
}

/// The backend failure `error`.
pub(crate) fn backend(error: impl std::error::Error + Send + Sync + 'static) -> StoreError {
    StoreError::Backend(Box::new(error))
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;
    use std::time::Duration;

    use ferrofed_registry::definition::store::StoreError;
    use ferrofed_testkit::listener::ListenerCertificates;
    use ferrohealth_secret::secret_url::SecretUrl;

    use std::sync::Arc;

    use ferrofed_testkit::kx::{FAMILY_OFFER, KxPeer};
    use rustls::crypto::aws_lc_rs::kx_group;
    use rustls::pki_types::ServerName;
    use rustls::{ClientConnection, NamedGroup};

    use super::{Connection, ConnectionError, Statement, Target, client_config};

    #[test]
    fn every_connection_runs_under_the_budget_as_its_server_timeouts_and_its_name() {
        let target = Target::new(
            &SecretUrl::new(
                "postgres://ferrofed@db.example.org/ferrofed?sslmode=verify-full&sslrootcert=system&options=-c%20search_path%3Dfed",
            ),
            Duration::from_millis(2500),
        )
        .unwrap();
        assert_eq!(
            target.config.get_ssl_mode(),
            tokio_postgres::config::SslMode::Require
        );
        assert_eq!(
            target.config.get_options(),
            Some(
                "-c search_path=fed -c statement_timeout=2500 -c lock_timeout=2500 \
                 -c idle_in_transaction_session_timeout=2500"
            )
        );
        assert_eq!(
            target.config.get_application_name(),
            Some(super::APPLICATION_NAME)
        );
    }

    /// A prepare that is never reached when the open fails first.
    fn prepared(_client: &mut tokio_postgres::Client) -> Statement<'_, ()> {
        Box::pin(async { Ok(()) })
    }

    /// The connection error inside `error`.
    fn connection_error(error: &StoreError) -> Option<&ConnectionError> {
        match error {
            StoreError::Backend(source) => source.downcast_ref::<ConnectionError>(),
            _ => None,
        }
    }

    #[test]
    fn the_ca_is_read_as_pem_and_anything_else_is_refused() {
        let certificates = ListenerCertificates::generate().unwrap();
        assert!(client_config(Some(certificates.ca())).is_ok());
        assert!(client_config(None).is_ok(), "the platform's roots");
        let refused = client_config(Some(
            "-----BEGIN CERTIFICATE-----\nnot base64 at all\n-----END CERTIFICATE-----\n",
        ))
        .err()
        .unwrap();
        assert!(matches!(refused, StoreError::Backend(_)), "{refused:?}");
    }

    #[test]
    fn the_sslrootcert_file_is_read_as_pem_and_one_without_a_certificate_is_refused() {
        let certificates = ListenerCertificates::generate().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (ca, empty) = (dir.path().join("ca.pem"), dir.path().join("empty.pem"));
        std::fs::write(&ca, certificates.ca()).unwrap();
        std::fs::write(&empty, "no certificate\n").unwrap();
        let url = |path: &std::path::Path| {
            SecretUrl::new(format!(
                "host=db.example.org user=ferrofed sslmode=verify-full sslrootcert='{}'",
                path.display()
            ))
        };
        assert!(Target::new(&url(&ca), Duration::from_secs(1)).is_ok());
        for refused in [empty, dir.path().join("absent.pem")] {
            let refused = Target::new(&url(&refused), Duration::from_secs(1))
                .err()
                .unwrap();
            assert!(
                matches!(connection_error(&refused), Some(ConnectionError::Ca)),
                "{refused:?}"
            );
        }
    }

    #[test]
    fn an_unparsable_url_is_refused_without_quoting_it() {
        let url = SecretUrl::new(String::from("postgres://u@h:x/d?password=example-s3cr3t"));
        let refused = Target::new(&url, Duration::from_secs(1)).err().unwrap();
        assert!(
            matches!(
                connection_error(&refused),
                Some(ConnectionError::Unparsable)
            ),
            "{refused:?}"
        );
        assert!(!format!("{refused} {refused:?}").contains("s3cr3t"));
    }

    #[test]
    fn a_pool_whose_database_cannot_be_reached_refuses_the_open() {
        let url = SecretUrl::new(String::from(
            "postgres://ferrofed@127.0.0.1:1/ferrofed?sslmode=require&connect_timeout=1",
        ));
        let target = Target::new(&url, Duration::from_secs(2)).unwrap();
        let size = NonZeroUsize::new(3).unwrap();
        let refused = Connection::pool(&target, "ferrofed-store-test", prepared, size)
            .err()
            .unwrap();
        assert!(matches!(refused, StoreError::Backend(_)), "{refused:?}");
    }

    /// The group the store's TLS client, trusting the certificate of `peer`,
    /// agrees on with it in one handshake.
    fn agreed_by_the_store(peer: &KxPeer) -> Option<NamedGroup> {
        let config = client_config(Some(peer.certificate())).expect("the CA reads");
        let name = ServerName::try_from("localhost").expect("a server name");
        let mut connection = ClientConnection::new(Arc::new(config), name).expect("a client");
        let mut socket = std::net::TcpStream::connect(peer.address()).expect("the peer listens");
        while connection.is_handshaking() {
            connection.complete_io(&mut socket).expect("the handshake");
        }
        connection
            .negotiated_key_exchange_group()
            .map(rustls::crypto::SupportedKxGroup::name)
    }

    #[test]
    fn the_store_client_prefers_x25519mlkem768() {
        let peer = KxPeer::start(vec![kx_group::X25519, kx_group::X25519MLKEM768])
            .expect("the peer starts");
        assert_eq!(Some(NamedGroup::X25519MLKEM768), agreed_by_the_store(&peer));
        assert_eq!(Ok(FAMILY_OFFER.to_vec()), peer.offered(0));
    }

    #[test]
    fn the_store_client_falls_back_to_a_classical_group() {
        // NOTE: rustls 0.23.49 `NamedGroup::rank`; the peer picks the group it ranks highest,
        // P-384 ahead of X25519, so the client's order shows in what it offered.
        let peer = KxPeer::start(vec![
            kx_group::SECP384R1,
            kx_group::X25519,
            kx_group::SECP256R1,
        ])
        .expect("the peer starts");
        assert_eq!(Some(NamedGroup::secp384r1), agreed_by_the_store(&peer));
        assert_eq!(Ok(FAMILY_OFFER.to_vec()), peer.offered(0));
    }
}
