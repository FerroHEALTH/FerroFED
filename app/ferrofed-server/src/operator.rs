// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The read-only operator surface on the client listener, under
//! `{base}/operator/`.
//!
//! It serves the integrity incidents, the `creating_system_id` routing
//! table, the stored-query registry, the record of the federated queries the
//! replica answered ([`crate::query_log`]), the record of the consent
//! pre-filter's decisions it made ([`crate::consent_log`]), the audit trail read
//! back from the Audit Record Repository ([`crate::audit::trail`]), the last observed state of each
//! dependency, each member node's answer times ([`crate::node_times`]), the
//! gateway's trust material ([`crate::trust_report`]), and how the process is
//! deployed. Every route is admitted by client
//! authentication only for a caller whose token carries the operator scope
//! its issuer's entry names
//! ([`Requirement::Operator`](crate::auth::permission::Requirement::Operator)).
//! It answers routing ids, states, counts and stored definitions only, the
//! bodies of [`ferrofed_operator_api::operator`], [`ferrofed_operator_api::health`],
//! [`ferrofed_operator_api::nodes`] and the ITS-REST `StoredQuery`, never a patient identifier (§5.4.1, N33),
//! and none of it is part of the ITS-REST surface. The listings answer one
//! page at a time, `offset` and `limit` in the query, at most [`MAX_PAGE`]
//! items, and each stored-query version says whether it is read-only. Every answer names the
//! replica that gave it, in the `ferrofed-replica` header and in each
//! report's `replica` member, because the state is that process's own. No
//! specification governs the operator surface: our own design.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::response::{IntoResponse, Response};
use ferrofed_operator_api::audit::AuditListRequest;
use ferrofed_operator_api::consent::{ConsentDecisions, ConsentListRequest, ConsentSummary};
use ferrofed_operator_api::nodes::NodeReport;
use ferrofed_operator_api::operator::{
    DeploymentReport, IncidentReport, MAX_PAGE, Page, PageRequest, StoredVersion, routing_table,
};
use ferrofed_operator_api::query::{QueryDetail, QueryListRequest, QueryLog, QuerySummary};
use ferrofed_registry::creating_system::LearnedMap;
use ferrofed_registry::definition::query_name;
use ferrofed_registry::replica::{HEADER, Replica};
use http::{HeaderMap, HeaderName, HeaderValue};
use jiff::Timestamp;
use openehr_its::rest::generated::definition::StoredQuery;
use openehr_its::rest::stored_query::QualifiedQueryName;

use crate::audit::trail::TrailError;
use crate::config::base_path::BasePath;
use crate::error::{self, Code};
use crate::node_times;
use crate::request_id;
use crate::state::AppState;

/// The prefix every operator route sits under, below `{base}`.
pub const PREFIX: &str = "/operator/";

/// The path of the incident report, below `{base}`.
pub const INCIDENTS: &str = "/operator/incidents";

/// The path of the `creating_system_id` routing table, below `{base}`.
pub const CREATING_SYSTEMS: &str = "/operator/creating-systems";

/// The path of the stored-query registry, below `{base}`.
pub const STORED_QUERIES: &str = "/operator/stored-queries";

/// The path of one stored query's versions by its qualified name, below
/// `{base}`.
pub const STORED_QUERY: &str = "/operator/stored-queries/{qualified_query_name}";

/// The path of the record of the federated queries this replica answered,
/// below `{base}`.
pub const QUERIES: &str = "/operator/queries";

/// The path of one recorded query by the gateway's request id, below
/// `{base}`.
pub const QUERY: &str = "/operator/queries/{query_id}";

/// The path of the record of the consent pre-filter's decisions this replica
/// made, below `{base}`.
pub const CONSENT: &str = "/operator/consent";

/// The path of the audit trail the gateway reads back from its Audit Record
/// Repository, below `{base}`.
pub const AUDIT: &str = "/operator/audit";

/// The path of one record of the audit trail by the repository's id, below
/// `{base}`.
pub const AUDIT_RECORD: &str = "/operator/audit/{record_id}";

/// The path of the gateway's trust material, below `{base}`
/// ([`crate::trust_report`]).
// NOTE: no specification governs this: our own design; the report names public material
// only, but which issuers and certificates the gateway trusts is the operator's.
pub const TRUST: &str = "/operator/trust";

/// The path of the dependency report, below `{base}`.
// NOTE: no specification governs this: our own design; the report names every member
// and which are down, so it is the operator's, behind the operator scope.
pub const DEPENDENCIES: &str = "/operator/dependencies";

/// The path of the report of each member node's answer times, below
/// `{base}`.
// NOTE: no specification governs this: our own design; the report names every member
// and how it answers, so it is the operator's, behind the operator scope.
pub const NODES: &str = "/operator/nodes";

/// The path of the deployment report, below `{base}`.
// NOTE: no specification governs this: our own design; the report names the profile, the
// development cross-reference, the version and the replica, and no setting value.
pub const DEPLOYMENT: &str = "/operator/deployment";

/// Whether `path` is the operator surface, or below it, under `base`.
#[must_use]
pub fn addresses(base: &BasePath, path: &str) -> bool {
    let operator = base.join(PREFIX.trim_end_matches('/'));
    path == operator
        || path
            .strip_prefix(operator.as_str())
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Returns the operator routes, added to the client surface, the trust
/// report served by `trust` ([`crate::trust_report::report`] over the gate
/// in place).
///
/// Every answer they give, the refusal of a page among them, names
/// `replica` in the [`HEADER`] response header, and each report names it in
/// its `replica` member as well.
pub fn routes(
    surface: axum::Router<Arc<AppState>>,
    replica: &Replica,
    trust: axum::routing::MethodRouter<Arc<AppState>>,
) -> axum::Router<Arc<AppState>> {
    // NOTE: no specification governs this: our own design; a replica name's form is a
    // header token's, so the value always builds, and one that did not would name nothing.
    let named = HeaderValue::from_str(replica.as_str()).ok();
    let operator = axum::Router::new()
        .route(INCIDENTS, axum::routing::get(incidents))
        .route(CREATING_SYSTEMS, axum::routing::get(creating_systems))
        .route(STORED_QUERIES, axum::routing::get(stored_queries))
        .route(STORED_QUERY, axum::routing::get(stored_query))
        .route(QUERIES, axum::routing::get(queries))
        .route(QUERY, axum::routing::get(query))
        .route(CONSENT, axum::routing::get(consent))
        .route(AUDIT, axum::routing::get(audit))
        .route(AUDIT_RECORD, axum::routing::get(audit_record))
        .route(DEPENDENCIES, axum::routing::get(dependencies))
        .route(NODES, axum::routing::get(nodes))
        .route(DEPLOYMENT, axum::routing::get(deployment))
        .route(TRUST, trust)
        .route_layer(axum::middleware::map_response(
            move |mut response: Response| {
                if let Some(value) = &named {
                    response
                        .headers_mut()
                        .insert(HeaderName::from_static(HEADER), value.clone());
                }
                std::future::ready(response)
            },
        ));
    surface.merge(operator)
}

/// `GET {base}/operator/dependencies`: the last observed state of each
/// member endpoint and service, always `200` ([`AppState::dependencies`]),
/// naming the replica that observed them.
async fn dependencies(
    State(state): State<Arc<AppState>>,
) -> Json<ferrofed_operator_api::health::DependencyReport> {
    Json(state.dependencies())
}

/// `GET {base}/operator/nodes`: every member node's state and answer
/// times as this replica observed them, always `200`
/// ([`node_times::report`]).
async fn nodes(State(state): State<Arc<AppState>>) -> Json<NodeReport> {
    Json(node_times::report(&state, Timestamp::now()))
}

/// `GET {base}/operator/deployment`: the deployment profile, the product
/// version, and the replica that answered; always `200`.
async fn deployment(State(state): State<Arc<AppState>>) -> Json<DeploymentReport> {
    Json(DeploymentReport {
        mode: state.mode(),
        product: crate::body::PRODUCT.to_owned(),
        version: crate::body::VERSION.to_owned(),
        replica: state.replica().to_string(),
    })
}

/// `GET {base}/operator/incidents`: every kind's count since the process
/// started, and the most recent incidents of each kind, naming the replica
/// that holds them.
async fn incidents(State(state): State<Arc<AppState>>) -> Json<IncidentReport> {
    let mut report = IncidentReport::current();
    report.replica = Some(state.replica().to_string());
    report.started = Some(state.started().to_string());
    Json(report)
}

/// `GET {base}/operator/queries`: one page of the records of the federated
/// queries this replica answered, newest first, that the request's
/// `result`, `search` and `node` admit, with the figures of the last 24 hours;
/// empty when the gateway runs without a federation.
async fn queries(
    State(state): State<Arc<AppState>>,
    Query(request): Query<QueryListRequest>,
    headers: HeaderMap,
) -> Response {
    let page = request.page();
    if !page.is_valid() {
        return page_refused(&headers);
    }
    let (page, summary) = state.federation().map_or_else(
        || (Page::of(Vec::new(), page), QuerySummary::default()),
        |federation| {
            federation
                .queries()
                .listed(Timestamp::now(), page, &request.filter())
        },
    );
    Json(QueryLog {
        page: page.answered_by(state.replica()),
        summary,
    })
    .into_response()
}

/// `GET {base}/operator/consent`: one page of the records of the consent
/// pre-filter's decisions this replica made, newest first, that the
/// request's `outcome`, `search` and `client` admit, with the figures of the
/// last 24 hours; empty when the gateway runs without a federation.
async fn consent(
    State(state): State<Arc<AppState>>,
    Query(request): Query<ConsentListRequest>,
    headers: HeaderMap,
) -> Response {
    if !request.page().is_valid() {
        return page_refused(&headers);
    }
    let (page, summary) = state.federation().map_or_else(
        || {
            (
                Page::of(Vec::new(), request.page()),
                ConsentSummary::default(),
            )
        },
        |federation| {
            federation
                .consent_decisions()
                .listed(Timestamp::now(), &request)
        },
    );
    Json(ConsentDecisions {
        page: page.answered_by(state.replica()),
        summary,
    })
    .into_response()
}

/// `GET {base}/operator/audit`: one page of the audit records the request's
/// range and filter admit, newest first, read back from the Audit Record
/// Repository ([`Trail::listed`](crate::audit::trail::Trail::listed)); `400` for a range that does not read, and
/// `424` `audit-trail-unavailable` for a repository that cannot be searched.
async fn audit(
    State(state): State<Arc<AppState>>,
    Query(request): Query<AuditListRequest>,
    headers: HeaderMap,
) -> Response {
    if !request.page().is_valid() {
        return page_refused(&headers);
    }
    match state.trail().listed(&request, Timestamp::now()).await {
        Ok(trail) => Json(trail).into_response(),
        Err(failure) => trail_failed(&failure, &headers),
    }
}

/// `GET {base}/operator/audit/{record_id}`: one record of the audit trail,
/// read back from the Audit Record Repository ([`Trail::entry`](crate::audit::trail::Trail::entry)); `404` when
/// it holds no record of the gateway's by that id.
async fn audit_record(
    State(state): State<Arc<AppState>>,
    Path(record_id): Path<String>,
    headers: HeaderMap,
) -> Response {
    match state.trail().entry(&record_id).await {
        Ok(Some(entry)) => Json(entry).into_response(),
        Ok(None) => error::fixed(Code::NotFound, request_id::of(&headers).unwrap_or_default()),
        Err(failure) => trail_failed(&failure, &headers),
    }
}

/// The answer of a read of the audit trail that failed: `400` for a range
/// that does not read, and otherwise `424`, its cause logged with its class.
fn trail_failed(failure: &TrailError, headers: &HeaderMap) -> Response {
    let request_id = request_id::of(headers).unwrap_or_default();
    match failure {
        TrailError::Instant(_) | TrailError::Range => {
            error::response(Code::ParameterInvalid, failure.to_string(), request_id)
        }
        TrailError::Repository(search) => {
            tracing::warn!(
                target: "ferrofed::audit",
                class = search.class(),
                error = crate::chain(failure),
                "the audit trail could not be read back for the operator"
            );
            error::fixed(Code::AuditTrailUnavailable, request_id)
        }
    }
}

/// `GET {base}/operator/queries/{query_id}`: the record of one query this
/// replica answered, while it keeps it; `404` otherwise.
async fn query(
    State(state): State<Arc<AppState>>,
    Path(query_id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let found = state
        .federation()
        .and_then(|federation| federation.queries().find(Timestamp::now(), &query_id));
    match found {
        Some(query) => Json(QueryDetail {
            query,
            replica: state.replica().to_string(),
        })
        .into_response(),
        None => error::fixed(Code::NotFound, request_id::of(&headers).unwrap_or_default()),
    }
}

/// The `400` of a page request outside the surface's bound.
fn page_refused(headers: &HeaderMap) -> Response {
    error::response(
        Code::ParameterInvalid,
        format!("limit must be from 1 to {MAX_PAGE}"),
        request_id::of(headers).unwrap_or_default(),
    )
}

/// `GET {base}/operator/creating-systems`: one page of the routing table of
/// the registry document and the learned mappings; empty when the gateway
/// runs without a registry.
async fn creating_systems(
    State(state): State<Arc<AppState>>,
    Query(page): Query<PageRequest>,
    headers: HeaderMap,
) -> Response {
    if !page.is_valid() {
        return page_refused(&headers);
    }
    let table = state.federation().map_or_else(Vec::new, |federation| {
        let learned: LearnedMap = federation.learned().clone();
        routing_table(federation.snapshot(), &learned)
    });
    Json(Page::of(table, page).answered_by(state.replica())).into_response()
}

/// One stored-query version as the operator surface lists it.
type Listed = StoredVersion<StoredQuery>;

/// `GET {base}/operator/stored-queries`: one page of the held versions, as
/// ITS-REST `StoredQuery`s each marked read-only or not; empty when the
/// gateway holds no stored-query registry.
async fn stored_queries(
    State(state): State<Arc<AppState>>,
    Query(page): Query<PageRequest>,
    headers: HeaderMap,
) -> Response {
    if !page.is_valid() {
        return page_refused(&headers);
    }
    match held(&state, None).await {
        Ok(listed) => Json(Page::of(listed, page).answered_by(state.replica())).into_response(),
        Err(Unread) => unread(&headers),
    }
}

/// `GET {base}/operator/stored-queries/{qualified_query_name}`: one page of
/// the versions held under that exact name, lowest first, as the listing
/// gives them; `404` when none is held.
// NOTE: no specification governs this: our own design; a reader of one name's
// versions gets them in one call instead of paging through every name.
async fn stored_query(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Query(page): Query<PageRequest>,
    headers: HeaderMap,
) -> Response {
    if !page.is_valid() {
        return page_refused(&headers);
    }
    let name = match query_name(&name) {
        Ok(name) => name,
        Err(refused) => {
            return error::response(
                Code::QueryNameInvalid,
                refused.to_string(),
                request_id::of(&headers).unwrap_or_default(),
            );
        }
    };
    match held(&state, Some(name)).await {
        Ok(listed) if listed.is_empty() => error::fixed(
            Code::StoredQueryUnknown,
            request_id::of(&headers).unwrap_or_default(),
        ),
        Ok(listed) => Json(Page::of(listed, page).answered_by(state.replica())).into_response(),
        Err(Unread) => unread(&headers),
    }
}

/// The stored-query store could not be read for the operator; the cause is
/// logged where it was met.
#[derive(Debug)]
struct Unread;

/// The `500` of a stored-query read that did not complete.
fn unread(headers: &HeaderMap) -> Response {
    error::fixed(Code::Internal, request_id::of(headers).unwrap_or_default())
}

/// Every version the registry holds, or with `name` every version of that
/// name, each marked read-only when the gateway reserves its namespace or the
/// store refuses every insert; empty when the gateway holds no registry.
///
/// # Errors
///
/// [`Unread`] when the store cannot be read, which is logged here.
async fn held(state: &AppState, name: Option<QualifiedQueryName>) -> Result<Vec<Listed>, Unread> {
    let Some(definitions) = state.definitions().map(Arc::clone) else {
        return Ok(Vec::new());
    };
    // NOTE: no specification governs this: our own design; a shared store is
    // read again first, on a thread that may block, as every stored-query read is.
    let read = tokio::task::spawn_blocking(move || {
        let refreshed = match &name {
            Some(name) => definitions.refresh_named(name),
            None => definitions.refresh(),
        };
        refreshed.map(|()| {
            let store_read_only = definitions.is_read_only();
            let held = match &name {
                Some(name) => definitions.versions(name),
                None => definitions.list(""),
            };
            held.iter()
                .map(|definition| StoredVersion {
                    definition: crate::facade::stored::its_rest(definition),
                    owner: crate::stored::owner(definition.name(), store_read_only),
                })
                .collect::<Vec<_>>()
        })
    })
    .await;
    match read {
        Ok(Ok(listed)) => Ok(listed),
        Ok(Err(failure)) => {
            tracing::error!(
                error = crate::chain(&failure),
                "the stored-query store could not be read for the operator"
            );
            Err(Unread)
        }
        Err(failure) => {
            tracing::error!(
                error = %failure,
                "the stored-query read for the operator did not complete"
            );
            Err(Unread)
        }
    }
}
