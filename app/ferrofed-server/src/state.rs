// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! What every handler shares: the phase of the process, the health registry,
//! the federation, the stored-query registry, and FerroFED's own store.

use std::path::PathBuf;
use std::sync::{Arc, PoisonError, RwLock};

use ferrofed_identity::profile::Profile;
use ferrofed_operator_api::operator::DeploymentMode;
use ferrofed_registry::definition::store::{DefinitionStore, Definitions, StoreError};
use ferrofed_registry::replica::Replica;
use ferrofed_registry::snapshot::RegistrySnapshot;
use ferrohealth_health::lifecycle::Lifecycle;
use ferrohealth_health::registry::{HealthIndicator, Registry};

use crate::binding::error::BindingError;
use crate::binding::process::{Processes, Sources};
use crate::binding::seam::FeedHost;
use crate::config::fhir::FhirSettings;
use crate::config::public_url::PublicUrl;
use crate::config::settings::Settings;
use crate::config::stored_queries::{Backend, Store};
use crate::config::transport::{self, CleartextError, ProtectedSite};
use crate::federation::{Federation, error::FederationError, registry::read_registry};
use crate::health::Built;
use crate::metrics::Metrics;
use crate::stored;
use ferrohealth_telemetry::section::TelemetrySection;
use ferrohealth_telemetry::telemetry::{InitError, Service, Telemetry};

/// The state the router is built over.
///
/// Every state starts booting, so readiness answers `503` until the run path
/// marks boot complete ([`Lifecycle::booted`]).
#[derive(Debug, Default)]
pub struct AppState {
    /// Where the process is in its life, which gates readiness.
    lifecycle: Lifecycle,
    /// The indicators readiness runs.
    health: Registry,
    /// The federation the ITS-REST façade queries, when a registry is set.
    ///
    /// A registry reload replaces it whole; a request takes the `Arc` once
    /// and keeps it to its end.
    federation: RwLock<Option<Arc<Federation>>>,
    /// The stored-query registry, when it is offered (§12.7). It sits beside
    /// the federation, which holds no store handle.
    definitions: Option<Arc<Definitions>>,
    /// FerroFED's own PostgreSQL store, when `[store]` is set; fixed for the
    /// life of the process.
    store: Option<Arc<crate::store::Store>>,
    /// The FHIR R4 face of the exchange format, when it is served (Regulation
    /// (EU) 2025/327 Annex II 2.1). It is fixed for the life of the process.
    fhir: Option<Arc<FhirSettings>>,
    /// The absolute URL clients reach `{base}` at, `gateway.public_url`, when
    /// it is set; the stored-query answers name their `Location` under it.
    public_url: Option<PublicUrl>,
    /// The metrics surface every recording site and the admin listener
    /// share; it outlives every federation a reload builds.
    metrics: Arc<Metrics>,
    /// What the bindings run for the life of the process, such as a care
    /// services directory or an identity feed; it outlives every federation
    /// a reload or a refresh builds.
    processes: Processes,
    /// The name of this process, which every operator report names; fixed
    /// for the life of the process.
    replica: Replica,
    /// When the process started, since when it keeps its own incidents.
    started: jiff::Timestamp,
    /// The deployment profile the process started with, which a reload
    /// never changes.
    mode: DeploymentMode,
    /// Where the audit records go and how the operator surface reads them
    /// back; fixed for the life of the process.
    trail: Arc<crate::audit::trail::Trail>,
    /// The certificate files of the listeners that serve TLS, which the
    /// trust report reads; fixed for the life of the process.
    listeners: crate::config::server::ListenerFiles,
}

/// A state that cannot be built from the settings.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum StateError {
    /// The federation cannot be built.
    #[error(transparent)]
    Federation(#[from] FederationError),
    /// The stored-query registry's store cannot be opened or read.
    #[error(
        "the {backend} stored-query store{} could not be opened",
        path.as_ref().map_or_default(|path| format!(" {}", path.display()))
    )]
    StoredQueries {
        /// The backend `stored_queries.backend` names.
        backend: Backend,
        /// The file or directory `stored_queries.path` names, for a backend
        /// that reads one; a connection string is never named.
        path: Option<PathBuf>,
        /// What the store reported.
        #[source]
        source: StoreError,
    },
    /// FerroFED's own store cannot be opened or migrated; the connection
    /// string is never named.
    #[error("FerroFED's own PostgreSQL store [store] could not be opened")]
    Store(#[source] StoreError),
    /// The meter provider of the metrics surface cannot be built.
    #[error("the metrics surface cannot be built")]
    Metrics(#[source] InitError),
    /// The gateway federates, and `[auth]` trusts no issuer, so no caller
    /// could ever be admitted (§13.1, N25).
    #[error(
        "the gateway federates, and [auth] names no issuer: every caller authenticates with an access token (§13.1, N25)"
    )]
    NoIssuer,
    /// A credential would travel over a URL that is not `https`, outside the
    /// development profile.
    #[error(transparent)]
    Cleartext(#[from] CleartextError),
    /// A binding's process cannot be built.
    #[error(transparent)]
    Binding(#[from] BindingError),
    /// The audit trail cannot be started.
    #[error(transparent)]
    Audit(#[from] crate::audit::AuditTrailError),
}

impl AppState {
    /// Returns the state `settings` describe.
    ///
    /// The registry document is loaded, the outbound clients built,
    /// FerroFED's own store opened and migrated when `[store]` is set, and
    /// the stored-query store opened with every definition it holds read,
    /// before the gateway serves. Each subsystem built gets a [`Built`]
    /// indicator, the store its own [`crate::store::ready::Ready`], which is down
    /// while the database does not answer, and no member node or identity
    /// source gets one. The state is booting
    /// until the run path marks boot complete. The metrics surface is built
    /// on a meter provider read by Prometheus alone, and the federation
    /// records its node requests through it. Every credential is held to the transport rule of
    /// [`transport::check`] before anything that could send one is built, and
    /// under the development profile each one that travels unencrypted
    /// is logged as a warning.
    ///
    /// # Errors
    /// Returns a [`StateError`] when the federation `settings` describe
    /// cannot be built, a credential would travel in cleartext outside the
    /// development profile, the stored-query store cannot be opened or read,
    /// or the metrics surface cannot be built.
    pub fn build(settings: &Settings) -> Result<Self, StateError> {
        Self::build_read(settings, read_registry(settings))
    }

    /// Returns the state `settings` describe, over `document`, the registry
    /// document [`read_registry`] read from the same settings.
    ///
    /// The boot reads the document once, before the startup banner, and
    /// builds over that read here ([`Federation::build`]).
    ///
    /// # Errors
    /// Returns the [`StateError`] [`AppState::build`] returns, the read's own
    /// error included.
    pub fn build_read(
        settings: &Settings,
        document: Option<Result<RegistrySnapshot, FederationError>>,
    ) -> Result<Self, StateError> {
        // NOTE: no specification governs this: our own design; a state built apart from
        // `serve` exports nothing, so its metrics are read by Prometheus alone.
        let telemetry = Telemetry::new(
            &TelemetrySection::default(),
            Service::new(crate::metrics::SCOPE, crate::body::VERSION),
        )
        .map_err(StateError::Metrics)?;
        Self::build_telemetered(settings, document, Arc::new(telemetry))
    }

    /// Returns the state `settings` describe over `document`, as
    /// [`AppState::build_read`] does, its instruments on the meter provider of
    /// `telemetry`, the one `serve` installed.
    ///
    /// # Errors
    /// Returns the [`StateError`] [`AppState::build`] returns, the read's own
    /// error included.
    pub fn build_telemetered(
        settings: &Settings,
        document: Option<Result<RegistrySnapshot, FederationError>>,
        telemetry: Arc<Telemetry>,
    ) -> Result<Self, StateError> {
        crate::binding::log_summary(settings);
        let federation = Federation::build(settings, document, None)?;
        let cleartext = transport::check(settings, federation.as_ref().map(Federation::snapshot))?;
        transport::warn(&cleartext);
        let usage = crate::metrics::group::window(
            settings.server.base_path.clone(),
            settings
                .fhir
                .as_ref()
                .map(|fhir| fhir.base.as_str().to_owned()),
        );
        let metrics = Arc::new(Metrics::new(telemetry, usage));
        let federation = federation.map(|federation| federation.metered(metrics.nodes()));
        let store = settings
            .store
            .as_ref()
            .map(|store| crate::store::Store::open(store).map(Arc::new))
            .transpose()
            .map_err(StateError::Store)?;
        let definitions = definitions(settings, federation.as_ref(), store.as_ref())?;
        let mut built: Vec<Arc<dyn HealthIndicator>> = vec![Arc::new(Built("configuration"))];
        if let Some(store) = &store {
            built.push(Arc::new(crate::store::ready::Ready::new(Arc::clone(store))));
        }
        if federation.is_some() {
            built.push(Arc::new(Built("registry")));
            built.push(Arc::new(Built("outbound_clients")));
        }
        if definitions.is_some() {
            built.push(Arc::new(Built("stored_queries")));
        }
        Ok(Self {
            lifecycle: Lifecycle::default(),
            health: Registry::new(built),
            federation: RwLock::new(federation.map(Arc::new)),
            definitions: definitions.map(Arc::new),
            store,
            fhir: settings.fhir.clone().map(Arc::new),
            public_url: settings.server.public_url.clone(),
            metrics,
            processes: Processes::build(settings)?,
            replica: settings.server.replica.clone(),
            started: jiff::Timestamp::now(),
            mode: match settings.profile {
                Profile::Production => DeploymentMode::Production,
                Profile::Development => DeploymentMode::Development,
            },
            trail: Arc::new(crate::audit::trail::Trail::of(settings)?),
            listeners: crate::config::server::ListenerFiles::of(
                settings.server.tls.as_ref(),
                settings.metrics.tls.as_ref(),
            ),
        })
    }

    /// Checks what `settings` describe without serving: the federation
    /// builds, every credential travels over `https` unless the profile is
    /// development ([`transport::check`]), and a read-only stored-query
    /// directory loads. A shared or embedded store is not opened, so the
    /// check reaches no database and takes no file lock, and nothing is
    /// written to disk: a spool directory a binding would create or write is
    /// checked in place ([`crate::binding::check_scope`], [`crate::audit::Checking`]).
    ///
    /// Returns the credentials that travel unencrypted under the
    /// development profile, so the caller can say so.
    ///
    /// # Errors
    /// Returns the [`StateError`] [`AppState::build`] would return for the
    /// federation, the transport of a credential, the definition files, or a
    /// spool directory.
    pub fn check(settings: &Settings) -> Result<Vec<ProtectedSite>, StateError> {
        let audit = crate::audit::Checking::enter();
        let scope = crate::binding::check_scope();
        let federation = Federation::load(settings)?;
        let cleartext = transport::check(settings, federation.as_ref().map(Federation::snapshot))?;
        Processes::build(settings)?;
        if let (Some(store @ Store::Files(_)), Some(federation)) =
            (&settings.stored_queries, federation.as_ref())
        {
            // NOTE: no specification governs this: our own design; reading the
            // files once refuses here what a start refuses, a reserved name included.
            opened(store, federation, None)?
                .load()
                .map_err(|source| refused(store, source))?;
        }
        drop(federation);
        drop(scope);
        drop(audit);
        Ok(cleartext)
    }

    /// Returns a booting state with `health` as its registry and no
    /// federation.
    #[must_use]
    pub fn with_health(health: Registry) -> Self {
        Self {
            lifecycle: Lifecycle::default(),
            health,
            federation: RwLock::new(None),
            definitions: None,
            store: None,
            fhir: None,
            public_url: None,
            metrics: Arc::default(),
            processes: Processes::default(),
            replica: Replica::default(),
            started: jiff::Timestamp::now(),
            mode: DeploymentMode::default(),
            trail: Arc::default(),
            listeners: crate::config::server::ListenerFiles::default(),
        }
    }

    /// Returns a booting state that serves the federated query over
    /// `federation`.
    #[must_use]
    pub fn with_federation(federation: Federation) -> Self {
        let metrics = Arc::new(Metrics::default());
        Self {
            lifecycle: Lifecycle::default(),
            health: Registry::default(),
            federation: RwLock::new(Some(Arc::new(federation.metered(metrics.nodes())))),
            definitions: None,
            store: None,
            fhir: None,
            public_url: None,
            metrics,
            processes: Processes::default(),
            replica: Replica::default(),
            started: jiff::Timestamp::now(),
            mode: DeploymentMode::default(),
            trail: Arc::default(),
            listeners: crate::config::server::ListenerFiles::default(),
        }
    }

    /// Returns the report `GET {base}/operator/dependencies` answers with: the last
    /// observed state of each member endpoint, of the resolver, of the
    /// consent pre-filter, of the localizer, and what each binding's
    /// processes indicate, such as a care services directory with why it is
    /// degraded.
    #[must_use]
    pub fn dependencies(&self) -> ferrofed_operator_api::health::DependencyReport {
        let mut report = self
            .federation()
            .map_or_default(|federation| federation.dependencies().report());
        report.bindings.extend(
            self.processes
                .indicate()
                .into_iter()
                .map(|(key, indication)| (key.to_owned(), indication)),
        );
        report.replica = Some(self.replica.to_string());
        report
    }

    /// Returns this state with `replica` as the name of its process.
    #[must_use]
    pub fn with_replica(mut self, replica: Replica) -> Self {
        self.replica = replica;
        self
    }

    /// Returns the name of this process, which every operator report names.
    #[must_use]
    pub const fn replica(&self) -> &Replica {
        &self.replica
    }

    /// Returns when the process started, which the incident report names.
    #[must_use]
    pub const fn started(&self) -> jiff::Timestamp {
        self.started
    }

    /// Returns the deployment profile the process started with, which the
    /// operator surface reports.
    #[must_use]
    pub const fn mode(&self) -> DeploymentMode {
        self.mode
    }

    /// Returns where the process is in its life, which gates readiness.
    #[must_use]
    pub const fn lifecycle(&self) -> &Lifecycle {
        &self.lifecycle
    }

    /// Returns the indicators readiness runs.
    #[must_use]
    pub const fn health(&self) -> &Registry {
        &self.health
    }

    /// Returns where the audit records go and how the operator surface
    /// reads them back.
    #[must_use]
    pub fn trail(&self) -> &Arc<crate::audit::trail::Trail> {
        &self.trail
    }

    /// Returns the certificate files of the listeners that serve TLS.
    #[must_use]
    pub fn listeners(&self) -> &crate::config::server::ListenerFiles {
        &self.listeners
    }

    /// Returns the federation, when the gateway federates.
    ///
    /// A request takes it once and keeps it to its end, so a registry reload
    /// never changes the membership under a running request.
    #[must_use]
    pub fn federation(&self) -> Option<Arc<Federation>> {
        // NOTE: no specification governs this: our own design; the lock guards
        // one `Arc` swap or clone, so a poisoned lock still holds a whole value.
        self.federation
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Puts `federation` in place of the running one, which the requests that
    /// already took it keep, and returns the running one.
    pub(crate) fn replace_federation(
        &self,
        federation: Arc<Federation>,
    ) -> Option<Arc<Federation>> {
        self.federation
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(federation)
    }

    /// Returns the metrics surface.
    #[must_use]
    pub fn metrics(&self) -> &Arc<Metrics> {
        &self.metrics
    }

    /// Returns the stored-query registry, when it is offered (§12.7).
    #[must_use]
    pub fn definitions(&self) -> Option<&Arc<Definitions>> {
        self.definitions.as_ref()
    }

    /// Returns FerroFED's own store, when `[store]` is set.
    #[must_use]
    pub fn store(&self) -> Option<&Arc<crate::store::Store>> {
        self.store.as_ref()
    }

    /// Returns the FHIR R4 face of the exchange format, when it is served.
    #[must_use]
    pub fn fhir(&self) -> Option<&Arc<FhirSettings>> {
        self.fhir.as_ref()
    }

    /// Returns the absolute URL clients reach `{base}` at, when
    /// `gateway.public_url` is set.
    #[must_use]
    pub fn public_url(&self) -> Option<&PublicUrl> {
        self.public_url.as_ref()
    }

    /// Returns what the bindings run for the life of the process.
    pub(crate) fn processes(&self) -> &Processes {
        &self.processes
    }

    /// Returns what the bindings run, to put a process in place.
    #[cfg(feature = "binding-ihe")]
    pub(crate) fn processes_mut(&mut self) -> &mut Processes {
        &mut self.processes
    }

    /// Returns this state keeping its registry in step with the `sources`
    /// the boot opened ([`read_source`](crate::federation::registry::read_source)).
    #[must_use]
    pub fn with_sources(mut self, sources: Sources) -> Self {
        self.processes.watch(sources);
        self
    }
}

/// Refuses a federating gateway whose `[auth]` trusts no issuer, which would
/// refuse every caller (§13.1, N25).
///
/// # Errors
/// Returns [`StateError::NoIssuer`] when `federates` and no issuer is
/// trusted.
pub fn admits_callers(settings: &Settings, federates: bool) -> Result<(), StateError> {
    if federates && settings.server.auth.issuers.is_empty() {
        return Err(StateError::NoIssuer);
    }
    Ok(())
}

/// The stored-query registry `settings` offer, over `federation`, which
/// executes its queries and admits the definitions a read-only directory
/// holds.
fn definitions(
    settings: &Settings,
    federation: Option<&Federation>,
    shared: Option<&Arc<crate::store::Store>>,
) -> Result<Option<Definitions>, StateError> {
    // NOTE: no specification governs this: our own design; configuration
    // refuses a registry without a registry document, so both are set together.
    let (Some(store), Some(federation)) = (settings.stored_queries.as_ref(), federation) else {
        return Ok(None);
    };
    Definitions::open(opened(store, federation, shared)?)
        .map(Some)
        .map_err(|source| refused(store, source))
}

/// The store `store` names, opened.
fn opened(
    store: &Store,
    federation: &Federation,
    shared: Option<&Arc<crate::store::Store>>,
) -> Result<Box<dyn DefinitionStore>, StateError> {
    stored::open(store, federation.context(), shared).map_err(|source| refused(store, source))
}

/// The refusal to open `store`, for `source`.
fn refused(store: &Store, source: StoreError) -> StateError {
    let path = match store {
        Store::Redb(path) | Store::Files(path) => Some(path.clone()),
        Store::Postgres => None,
    };
    StateError::StoredQueries {
        backend: store.backend(),
        path,
        source,
    }
}

#[cfg(feature = "binding-ihe")]
impl AppState {
    /// Returns this state keeping its registry in step with `directory`,
    /// whose last observed state `{base}/operator/dependencies` reports.
    #[must_use]
    pub fn watching(
        mut self,
        directory: Arc<crate::binding::ihe::mcsd::registry::DirectoryRegistry>,
    ) -> Self {
        self.processes_mut().ihe.directory = Some(directory);
        self
    }

    /// Returns the PMIR identity feed, when `[pmir]` is set.
    #[must_use]
    #[expect(
        clippy::same_name_method,
        reason = "the inherent method is the type's own API, and the trait implementation forwards to it so a caller can hold the type behind the trait"
    )]
    pub fn identity_feed(&self) -> Option<&Arc<crate::binding::ihe::pmir::IdentityFeed>> {
        self.processes().ihe.identity_feed.as_ref()
    }

    /// Returns the care services directory the registry is kept in step
    /// with, when it is read from one.
    #[must_use]
    pub fn directory(
        &self,
    ) -> Option<&Arc<crate::binding::ihe::mcsd::registry::DirectoryRegistry>> {
        self.processes().ihe.directory.as_ref()
    }
}

impl FeedHost for AppState {
    #[cfg(feature = "binding-ihe")]
    fn identity_feed(&self) -> Option<&Arc<crate::binding::ihe::pmir::IdentityFeed>> {
        Self::identity_feed(self)
    }

    #[cfg(feature = "binding-ihe")]
    fn feed_counted(&self, result: crate::metrics::identity_feed::FeedResult) {
        self.metrics().identity_feed(result);
    }

    #[cfg(feature = "binding-ihe")]
    fn identity_changed(
        &self,
        change: Option<&ferrofed_identity::session::IdentityChange>,
    ) -> Option<usize> {
        let federation = self.federation()?;
        Some(change.map_or(0, |change| federation.identity_changed(change)))
    }
}
