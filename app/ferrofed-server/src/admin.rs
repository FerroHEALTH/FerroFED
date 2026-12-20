// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The admin listener: the operator's surface beside the client face, bound
//! only when `[metrics] listen` is set, to a loopback address unless
//! `[metrics] allow_remote` allows another.
//!
//! It serves the Prometheus text exposition at `GET /metrics`
//! ([`metrics`]), and the distribution of a stored-query version the
//! registry holds to the members that miss it at `POST`
//! [`DISTRIBUTE`], and the clear of one `ehr_id` from this process's
//! routing state at `POST` [`CLEAR_EHR_ID`], and the export of the routing
//! state this process learned at `POST` [`EXPORT_IDENTITY_STATE`], and the
//! probe of one member node at `POST` [`node_times::PROBE`], and the
//! reload `SIGHUP` asks for at `POST` [`RELOAD`], for a container no
//! signal reaches ([`router`]), with the running configuration
//! at `GET` [`crate::running::RUNNING`] beside it, a read. Under
//! `config.ui = "managed"` it also serves the configuration revisions under
//! `/admin/config` ([`revision::routes`], [`router`]), whose reads
//! pass [`operator_read`]. Every other path is `404`. No route is on the
//! gateway's client listener, and none is part of the ITS-REST surface.
//!
//! Every write or administrative action, the distribution, the clear, the export, the probe and the reload among them, is
//! admitted by the gateway's client authentication ([`Gate`](crate::auth::Gate), built from
//! `[auth]`) only for a caller whose token carries `[auth] product_scope`,
//! from any peer ([`operator_only`]). Under `profile = "development"` a
//! loopback peer that presents no credential is admitted as well. `GET
//! /metrics` is open unless `[metrics] scrape_clients` names clients, and
//! then answers only a scrape whose client-credentials token a trusted
//! issuer signed for one of them ([`scrape`]). Every refusal
//! is an [`AdminRefusal`], and every write action that ran is recorded with
//! its [`Operator`].
// NOTE: no specification governs this: our own design; §12.7 gives drift repair
// no request, so the gateway offers it to the operator only, beside the metrics.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::connect_info::ConnectInfo;
use axum::extract::rejection::ExtensionRejection;
use axum::extract::{Extension, MatchedPath, Path, Request, State};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use ferrofed_identity::profile::Profile;
use ferrofed_operator_api::operator::ClearRequest;
use ferrofed_operator_api::revision::{Author, REASON_LIMIT};
use ferrofed_registry::export::IdentityStateExport;
use ferrofed_registry::id::EhrId;
use http::{HeaderMap, HeaderValue, StatusCode, header};

use crate::audit::operator::{Recording, RevisionNote};
use crate::audit::trail::Trail;
use crate::auth::operator::Operator;
use crate::auth::permission::Requirement;
use crate::auth::refusal::{MachineRefusal, Refused};
use crate::auth::trust::Trust;
use crate::config::auth::AuthSettings;
use crate::config::settings::Settings;
use crate::error::{self, Code};
use crate::facade::stored;
use crate::metrics;
use crate::node_times;
use crate::reload::{self, Reloader};
use crate::request_id;
use crate::revision;
use crate::revision::routes::Managed;
use crate::security::Event;
use crate::state::AppState;

/// The path of the operator's distribution of a held stored-query version:
/// the qualified name and the `major.minor.patch` version, as ITS-REST's
/// Definition API spells them.
pub const DISTRIBUTE: &str = "/admin/stored-queries/{qualified_query_name}/{version}/distribute";

/// The path of the operator's clear of one `ehr_id`, a node-local
/// identifier, from this process's `ehr_id` index and resolution bindings.
pub const CLEAR_EHR_ID: &str = "/admin/ehr-ids/{ehr_id}/clear";

/// The path of the operator's clear of the `ehr_id` a kept collision
/// incident is about, named by its sequence in the incident report.
pub const CLEAR_INCIDENT: &str = "/admin/incidents/{sequence}/clear";

/// The path of the operator's export of the routing state this process
/// learned, for a system that replaces the gateway.
pub const EXPORT_IDENTITY_STATE: &str = "/admin/identity-state/export";

/// The path of the operator's reload of the configuration file, the same
/// reload `SIGHUP` asks for ([`Reloader::reload`]).
pub const RELOAD: &str = "/admin/reload";

/// Why the admin listener refused a request before its route read anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum AdminRefusal {
    /// Client authentication refused the caller of a write action: no
    /// credential, one that does not verify, or a token without the
    /// product scope.
    #[error("client authentication refused the caller of an admin action: {}", .0.refusal.description())]
    Caller(Refused),
    /// A scrape of `GET /metrics` carries no Basic credential of a user in
    /// `[metrics] scrape_clients`.
    #[error("the scrape carries no Basic credential of a scrape user: {}", .0.reason())]
    Scrape(MachineRefusal),
}

impl AdminRefusal {
    /// The security event the refusal is counted as.
    #[must_use]
    pub const fn event(self) -> Event {
        match self {
            Self::Caller(_) => Event::AdminWriteRefused,
            Self::Scrape(_) => Event::ScrapeRefused,
        }
    }

    /// The reason the security log names.
    #[must_use]
    pub const fn reason(self) -> &'static str {
        match self {
            Self::Caller(refused) => refused.refusal.reason(),
            Self::Scrape(refusal) => refusal.reason(),
        }
    }

    /// The answer to the refused request, its challenge naming `realm`: the
    /// gate's answer for a caller, and the bearer challenge of RFC 6750 for a
    /// scrape.
    #[must_use]
    pub fn response(self, realm: &str, request_id: &str) -> Response {
        match self {
            Self::Caller(refused) => refused.refusal.response(realm, request_id),
            Self::Scrape(refusal) => refusal.response(realm, request_id),
        }
    }
}

/// Who the admin listener admits: the verifier of `[auth]`, the deployment
/// profile, and the clients a scrape may authenticate as.
#[derive(Debug)]
pub struct Access {
    /// The verifier of every write action's caller and every scrape,
    /// replaced whole on a reload.
    trust: Arc<Trust>,
    /// The deployment profile.
    profile: Profile,
    /// The Basic users a scrape may authenticate as; empty leaves the
    /// scrape open.
    scrape_clients: Vec<String>,
    /// Where every admitted write action is recorded, the state's trail
    /// once [`router`] serves the access.
    trail: Option<Arc<Trail>>,
}

impl Access {
    /// Returns the access that verifies a write action's caller as `auth`
    /// describes, under `profile`, with `scrape_clients` guarding the scrape.
    #[must_use]
    pub fn new(auth: &AuthSettings, profile: Profile, scrape_clients: Vec<String>) -> Self {
        Self::sharing(Arc::new(Trust::new(auth)), profile, scrape_clients)
    }

    /// Returns the access that verifies a write action's caller with the
    /// gate `trust` holds when the request arrives, the one the client
    /// listener shares, so a reload of `[auth]` reaches both.
    #[must_use]
    pub fn sharing(trust: Arc<Trust>, profile: Profile, scrape_clients: Vec<String>) -> Self {
        Self {
            trust,
            profile,
            scrape_clients,
            trail: None,
        }
    }

    /// Returns the access `settings` describe: `[auth]`, the profile, and
    /// `[metrics] scrape_clients`.
    #[must_use]
    pub fn of(settings: &Settings) -> Self {
        Self::new(
            &settings.server.auth,
            settings.profile,
            settings.metrics.scrape_clients.clone(),
        )
    }

    /// Returns the realm every challenge of the gate in place names.
    fn realm(&self) -> String {
        self.trust.gate().realm().to_owned()
    }

    /// Admits the caller of a write action with `headers` from `peer`, and
    /// returns the operator it admitted.
    ///
    /// # Errors
    /// Returns [`AdminRefusal::Caller`] with the gate's refusal.
    pub async fn admit_operator(
        &self,
        peer: Option<SocketAddr>,
        headers: &HeaderMap,
    ) -> Result<Operator, AdminRefusal> {
        let gate = self.trust.gate();
        // NOTE: no specification governs this: our own design; development keeps the
        // credential-less loopback operator, and every other profile asks the gate.
        if self.profile == Profile::Development
            && !gate.presents_credential(headers)
            && peer.is_some_and(|peer| peer.ip().is_loopback())
        {
            return Ok(Operator::DevelopmentLoopback);
        }
        gate.admit((headers, None), (Requirement::Operator, None), false)
            .await
            .map(|caller| Operator::Verified(Box::new(caller)))
            .map_err(AdminRefusal::Caller)
    }

    /// Admits a scrape with `headers`: any, unless scrape users are named,
    /// and then one whose client-credentials token names one of them.
    ///
    /// # Errors
    /// Returns [`AdminRefusal::Scrape`] with the gate's refusal of the scrape's
    /// token.
    pub async fn admit_scrape(&self, headers: &HeaderMap) -> Result<(), AdminRefusal> {
        if self.scrape_clients.is_empty() {
            return Ok(());
        }
        self.trust
            .gate()
            .admit_machine(headers, &self.scrape_clients)
            .await
            .map(|_user| ())
            .map_err(AdminRefusal::Scrape)
    }
}

/// Returns the admin listener's application over `state`, admitting as
/// `access` says.
///
/// It serves `GET /metrics`, `POST` [`DISTRIBUTE`], `POST` [`CLEAR_EHR_ID`],
/// `POST` [`CLEAR_INCIDENT`], `POST` [`EXPORT_IDENTITY_STATE`] and `POST` [`node_times::PROBE`], and
/// `404` on every other path.
///
/// A development profile admits a loopback peer to the write actions
/// without a credential; the peer is the [`ConnectInfo<SocketAddr>`] the
/// server records, so the application is served with
/// `into_make_service_with_connect_info::<SocketAddr>()`.
///
/// With `managed` set (`config.ui = "managed"`) the configuration revisions
/// of [`revision::routes`] stand beside them; without it, as under
/// `config.ui = "off"`, no revision route exists and each of their paths is
/// `404`.
///
/// With `reloader` set, `POST` [`RELOAD`] and `GET`
/// [`crate::running::RUNNING`] stand beside them. The reload is a write
/// action: admitted for the operator scope and recorded with its operator
/// ([`operator_only`]); the running configuration is a read
/// ([`operator_read`]). Without `reloader` both paths are `404`.
pub fn router(
    state: Arc<AppState>,
    access: Access,
    managed: Option<Arc<Managed>>,
    reloader: Option<Arc<Reloader>>,
) -> Router {
    let access = Arc::new(Access {
        trail: Some(Arc::clone(state.trail())),
        ..access
    });
    let metrics = metrics::routes(state.metrics())
        .route_layer(middleware::from_fn_with_state(Arc::clone(&access), scrape));
    let mut app = Router::new()
        .route(DISTRIBUTE, post(distribute))
        .route(CLEAR_EHR_ID, post(clear_ehr_id))
        .route(CLEAR_INCIDENT, post(clear_incident))
        .route(EXPORT_IDENTITY_STATE, post(export_identity_state))
        .route(node_times::PROBE, post(node_times::probe))
        .route_layer(middleware::from_fn_with_state(
            Arc::clone(&access),
            operator_only,
        ))
        .with_state(state)
        .merge(metrics);
    if let Some(reloader) = reloader {
        let running = crate::running::routes(Arc::clone(&reloader)).route_layer(
            middleware::from_fn_with_state(Arc::clone(&access), operator_read),
        );
        app = app.merge(running);
        let reloading = Router::new()
            .route(RELOAD, post(reload::action::reload))
            .route_layer(middleware::from_fn_with_state(
                Arc::clone(&access),
                operator_only,
            ))
            .with_state(reloader);
        app = app.merge(reloading);
    }
    if let Some(managed) = managed {
        let writes = revision::routes::writes(Arc::clone(&managed)).route_layer(
            middleware::from_fn_with_state(Arc::clone(&access), operator_only),
        );
        let reads = revision::routes::reads(managed)
            .route_layer(middleware::from_fn_with_state(access, operator_read));
        app = app.merge(writes).merge(reads);
    } else {
        // NOTE: no specification governs this: our own design; a console tells an
        // unmanaged gateway from a wrong admin URL by this code, not by a bare 404.
        let unmanaged = Router::new()
            .route(revision::routes::CONFIG, get(unmanaged))
            .route_layer(middleware::from_fn_with_state(access, operator_read));
        app = app.merge(unmanaged);
    }
    app.fallback(|| async { StatusCode::NOT_FOUND })
}

/// Returns the address and the application of the admin listener
/// `settings` describe over `state`, or `None` when `[metrics] listen` is
/// unset, so no admin route exists.
#[must_use]
pub fn listener(settings: &Settings, state: &Arc<AppState>) -> Option<(SocketAddr, Router)> {
    settings.metrics.listen.map(|address| {
        let app = router(Arc::clone(state), Access::of(settings), None, None);
        (address, app)
    })
}

/// Binds the admin listener at `address`, logging the address it bound and
/// whether it serves TLS (`tls`).
///
/// The server serves it beside the client listener and drains both
/// together (`ferrohealth_server::serve::run_all`).
///
/// # Errors
/// Returns the I/O error of binding `address` or of reading the address
/// bound.
pub async fn bind(address: SocketAddr, tls: bool) -> std::io::Result<tokio::net::TcpListener> {
    let bound = tokio::net::TcpListener::bind(address).await?;
    // NOTE: no specification governs this: our own design; the bound address, so a
    // listener configured on port 0 names the port the system gave it.
    let local = bound.local_addr()?;
    tracing::info!(
        listen = %local,
        tls,
        path = metrics::PATH,
        distribute = DISTRIBUTE,
        clear_ehr_id = CLEAR_EHR_ID,
        clear_incident = CLEAR_INCIDENT,
        export_identity_state = EXPORT_IDENTITY_STATE,
        probe = node_times::PROBE,
        reload = RELOAD,
        "serving the admin listener"
    );
    Ok(bound)
}

/// Serves the admin listener's `app` on `listener`, plain or over `tls`,
/// until the process ends, each request carrying its connection's peer for
/// [`operator_only`] (`ferrohealth_server::serve`).
///
/// # Errors
/// Returns the error of a listener that fails.
pub async fn serve(
    listener: tokio::net::TcpListener,
    app: Router,
    tls: Option<Arc<ferrohealth_server::tls::ReloadableTls>>,
) -> Result<ferrohealth_server::serve::Drained, ferrohealth_server::serve::ServeError> {
    ferrohealth_server::serve::run_with_tls(
        listener,
        app,
        &ferrohealth_server::section::ServerSection::default(),
        tls,
        ferrohealth_health::lifecycle::Lifecycle::default(),
        std::future::pending(),
    )
    .await
}

/// The middleware in front of every write action: a caller the gate admits
/// with the operator scope passes ([`Access::admit_operator`]).
///
/// Every other request is answered with its [`AdminRefusal`] before the
/// action reads anything. An admitted action is recorded before it runs,
/// and its outcome once it has answered or was abandoned.
pub async fn operator_only(
    State(access): State<Arc<Access>>,
    peer: Result<ConnectInfo<SocketAddr>, ExtensionRejection>,
    mut request: Request,
    next: Next,
) -> Response {
    // NOTE: no specification governs this: our own design; a peer the server did
    // not record is read as unknown, so it is never the loopback operator.
    let peer = peer.ok().map(|ConnectInfo(peer)| peer);
    match access.admit_operator(peer, request.headers()).await {
        Ok(operator) => {
            let template = request
                .extensions()
                .get::<MatchedPath>()
                .map_or("unmatched", MatchedPath::as_str);
            let action = format!("{} {template}", request.method());
            let note = RevisionNote::default();
            request.extensions_mut().insert(operator.clone());
            request.extensions_mut().insert(note.clone());
            let recorder = access.trail.as_deref().and_then(Trail::recorder);
            let recording = match recorder {
                Some((recorder, endpoint)) => {
                    let request_id = request_id::of(request.headers()).map(str::to_owned);
                    let begun = Recording::begin(
                        recorder,
                        endpoint,
                        (operator.clone(), action.clone()),
                        (request_id, peer),
                        note,
                    )
                    .await;
                    match begun {
                        Ok(recording) => Some(recording),
                        Err(failure) => {
                            tracing::error!(
                                target: crate::security::TARGET,
                                error = crate::chain(&failure),
                                action = action.as_str(),
                                "an operator action was refused: its audit record has no room"
                            );
                            return error::fixed(
                                Code::AccessUnrecorded,
                                request_id::of(request.headers()).unwrap_or_default(),
                            );
                        }
                    }
                }
                None => None,
            };
            let mut running = Running::begin(operator, action);
            let response = next.run(request).await;
            running.answered(response.status());
            if let Some(recording) = recording
                && let Err(failure) = recording.finish(response.status()).await
            {
                // NOTE: no specification governs this: our own design; the action has taken
                // effect, so its answer stands, and the lost record is logged where it was met.
                tracing::error!(
                    target: crate::security::TARGET,
                    error = crate::chain(&failure),
                    "an operator action could not be recorded in its reserved place"
                );
            }
            response
        }
        Err(refusal) => refuse(&access, refusal, request.headers()),
    }
}

/// The middleware in front of every read of the configuration revisions.
///
/// A caller the gate admits with the operator scope passes, as in front of
/// a write action ([`Access::admit_operator`]), and the read is not
/// recorded as an action.
pub async fn operator_read(
    State(access): State<Arc<Access>>,
    peer: Result<ConnectInfo<SocketAddr>, ExtensionRejection>,
    request: Request,
    next: Next,
) -> Response {
    let peer = peer.ok().map(|ConnectInfo(peer)| peer);
    match access.admit_operator(peer, request.headers()).await {
        Ok(_operator) => next.run(request).await,
        Err(refusal) => refuse(&access, refusal, request.headers()),
    }
}

/// An admitted write action, recorded under `ferrofed::security` before it
/// has any effect, whose outcome is recorded when it is dropped.
///
/// Each record carries the operator's issuer and subject, the method and
/// route template of the action, the outcome on the closing record, and the
/// time, and nothing else: no credential, header, path value or body. An
/// action dropped before it answered, its client gone or its handler
/// panicking, closes with the outcome `abandoned`. The subject is the one
/// the issuer put in the token, which may name a person; it is kept as
/// issued, because a per-process keyed hash could not attribute an action
/// once the process restarts.
#[derive(Debug)]
struct Running {
    /// The operator who runs the action.
    operator: Operator,
    /// The method and the route template.
    action: String,
    /// The status the action was answered, once it was.
    status: Option<StatusCode>,
}

impl Running {
    /// Counts and records `operator` beginning `action`.
    fn begin(operator: Operator, action: String) -> Self {
        Event::AdminWriteAdmitted.record();
        // NOTE: no specification governs this: our own design; tracing returns no error,
        // so the record cannot refuse the action, and the security target is never filtered.
        tracing::info!(
            target: crate::security::TARGET,
            event = Event::AdminWriteAdmitted.as_str(),
            issuer = operator.issuer(),
            subject = operator.subject(),
            action = action.as_str(),
            at = %jiff::Timestamp::now(),
            "an operator began a write action on the admin listener"
        );
        Self {
            operator,
            action,
            status: None,
        }
    }

    /// Notes the `status` the action was answered.
    fn answered(&mut self, status: StatusCode) {
        self.status = Some(status);
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let outcome = self.status.map_or_else(
            || String::from("abandoned"),
            |status| status.as_u16().to_string(),
        );
        tracing::info!(
            target: crate::security::TARGET,
            event = FINISHED,
            issuer = self.operator.issuer(),
            subject = self.operator.subject(),
            action = self.action.as_str(),
            outcome,
            at = %jiff::Timestamp::now(),
            "an operator's write action on the admin listener ended"
        );
    }
}

/// The `event` of the record that closes an admitted write action.
pub const FINISHED: &str = "admin-write-finished";

/// The middleware in front of `GET /metrics`: a scrape passes unless
/// scrape users are named and the scrape authenticates as none of them
/// ([`Access::admit_scrape`]).
pub async fn scrape(State(access): State<Arc<Access>>, request: Request, next: Next) -> Response {
    match access.admit_scrape(request.headers()).await {
        Ok(()) => next.run(request).await,
        Err(refusal) => refuse(&access, refusal, request.headers()),
    }
}

/// Counts, logs and answers `refusal` of a request with `headers`.
fn refuse(access: &Access, refusal: AdminRefusal, headers: &HeaderMap) -> Response {
    refusal.event().record();
    let check = match refusal {
        AdminRefusal::Caller(refused) => refused
            .check
            .map(ferrohealth_smart::refusal::Reason::as_str),
        AdminRefusal::Scrape(_) => None,
    };
    tracing::warn!(
        target: crate::security::TARGET,
        event = refusal.event().as_str(),
        reason = refusal.reason(),
        check,
        "a request to the admin listener was refused at its authentication"
    );
    refusal.response(&access.realm(), request_id::of(headers).unwrap_or_default())
}

/// `POST` [`DISTRIBUTE`]: the registry's held copy sent to the members the
/// targeting headers name (`facade::stored::distribute_held`).
async fn distribute(
    State(state): State<Arc<AppState>>,
    Path((name, version)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    stored::distribute_held(&state, (&name, &version), (&headers, &body)).await
}

/// `GET` [`revision::routes::CONFIG`] under `config.ui = "off"`: `404`
/// (`configuration-unmanaged`), so a caller learns the gateway serves no
/// configuration revisions rather than that the path is unknown.
async fn unmanaged(headers: HeaderMap) -> Response {
    error::fixed(
        Code::ConfigurationUnmanaged,
        request_id::of(&headers).unwrap_or_default(),
    )
}

/// `POST` [`CLEAR_EHR_ID`]: forgets the path `ehr_id` from this process's
/// `ehr_id` index and from the resolution bindings of every session, and
/// answers `200` with the
/// [`ClearedEhrId`](ferrofed_operator_api::operator::ClearedEhrId) saying what was held.
///
/// The body is a [`ClearRequest`]: the operator's reason, kept with the
/// clear and listed with the operator in the incident report. An `ehr_id`
/// this process holds nothing for answers `200` too, with `held` saying
/// `nothing`: each replica holds its own routing state, so another replica
/// may still hold it. It is refused with `400` (`ehr-id-invalid`) for a
/// path value that is no `HIER_OBJECT_ID`, `400` (`body-invalid`) for a body
/// that is no [`ClearRequest`] or whose reason is empty or longer than
/// [`REASON_LIMIT`], and `501` when the gateway runs without a registry.
// NOTE: §12b.2, §18: remedying a collision is the federation's governance, and
// only the operator can observe a node's remedy, so the clear is theirs alone.
async fn clear_ehr_id(
    State(state): State<Arc<AppState>>,
    Path(ehr_id): Path<String>,
    Extension(operator): Extension<Operator>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let request_id = request_id::of(&headers).unwrap_or_default();
    let Some(reason) = clear_reason(&body) else {
        return refuse_clear_body(request_id);
    };
    let Ok(ehr_id) = EhrId::new(ehr_id) else {
        return error::fixed(Code::EhrIdInvalid, request_id);
    };
    let Some(federation) = state.federation() else {
        return error::fixed(Code::NotImplemented, request_id);
    };
    Json(federation.clear_ehr_id(&ehr_id, (Author::from(&operator), reason))).into_response()
}

/// The operator's reason a clear's `body` gives, trimmed, when it is a
/// [`ClearRequest`] whose reason is 1 to [`REASON_LIMIT`] characters.
// NOTE: no specification governs this: our own design; a body that is no clear
// request gives no reason, so it is refused as one whose reason is empty.
fn clear_reason(body: &[u8]) -> Option<String> {
    let request = serde_json::from_slice::<ClearRequest>(body).ok()?;
    ferrofed_operator_api::revision::reason(&request.reason).map(str::to_owned)
}

/// The `400` (`body-invalid`) of a clear whose body gives no reason.
fn refuse_clear_body(request_id: &str) -> Response {
    let message = format!(
        r#"a clear takes {{"reason": "<text>"}}, a reason of 1 to {REASON_LIMIT} characters"#
    );
    error::response(Code::BodyInvalid, message, request_id)
}

/// `POST` [`CLEAR_INCIDENT`]: the clear of [`CLEAR_EHR_ID`] for the
/// `ehr_id` the kept incident numbered `sequence` is about, answered alike.
///
/// The operator console names an incident by its sequence, so no `ehr_id`
/// passes through a browser, and an `ehr_id` that is no bare UUID, which
/// the incident report leaves out, is cleared too. It is refused with `404`
/// (`not-found`) when this process keeps no incident with that number or
/// the incident is about no `ehr_id`, `400` (`body-invalid`) for a body
/// that gives no reason, and `501` when the gateway runs without a
/// registry.
// NOTE: §12b.2, §18 leave the remedy to the federation; the sequence is this
// replica's own, so each replica's incidents are cleared on that replica.
async fn clear_incident(
    State(state): State<Arc<AppState>>,
    Path(sequence): Path<String>,
    Extension(operator): Extension<Operator>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let request_id = request_id::of(&headers).unwrap_or_default();
    let Some(reason) = clear_reason(&body) else {
        return refuse_clear_body(request_id);
    };
    let Some(ehr_id) = sequence
        .parse::<u64>()
        .ok()
        .and_then(ferrofed_registry::incident::ehr_id_of)
    else {
        return error::response(
            Code::NotFound,
            "this replica keeps no incident about an ehr_id with that number",
            request_id,
        );
    };
    let Some(federation) = state.federation() else {
        return error::fixed(Code::NotImplemented, request_id);
    };
    Json(federation.clear_ehr_id(&ehr_id, (Author::from(&operator), reason))).into_response()
}

/// The message of an export that carries a body.
const EXPORT_TAKES_NO_BODY: &str = "the export of the identity state takes no body";

/// `POST` [`EXPORT_IDENTITY_STATE`]: answers `200` with the
/// [`IdentityStateExport`] of this process, marked `Cache-Control: no-store`.
///
/// The action takes no `body`. It is refused with `400` (`body-invalid`)
/// for a body, and `501` when the gateway runs without a registry. Each
/// replica learns its own maps, so the export names the replica
/// (`gateway.replica`).
// NOTE: Regulation (EU) 2025/327 Annex II 2.6; a POST, so the export is admitted and
// recorded with its operator as every admin action is: our own design.
async fn export_identity_state(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let request_id = request_id::of(&headers).unwrap_or_default();
    if !body.is_empty() {
        return error::response(Code::BodyInvalid, EXPORT_TAKES_NO_BODY, request_id);
    }
    let Some(federation) = state.federation() else {
        return error::fixed(Code::NotImplemented, request_id);
    };
    let export: IdentityStateExport = federation.export_identity_state(state.replica());
    (
        [(header::CACHE_CONTROL, HeaderValue::from_static("no-store"))],
        Json(export),
    )
        .into_response()
}
