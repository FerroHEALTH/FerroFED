// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The operator's record of one federated query ([`crate::query_log`]): who
//! asked, what ran, how each member answered and how the query settled.
//!
//! The record keeps no patient identifier, no parameter value and no row
//! (§5.4.1, N33). It keeps the node AQL the gateway printed only for an ad
//! hoc query that bound no parameter and is scoped to no `ehr_id` but a bare
//! UUID, because a bound parameter's value is a literal in that text; a
//! refused query keeps none. No specification governs the record: our own
//! design.

use std::time::Instant;

use ferrofed_engine::fanout::FederatedAnswer;
use ferrofed_identity::role::behalf::OnBehalfOf;
use ferrofed_operator_api::query::{NodeAnswer, QueryRecord, QueryResult, StoredRef};
use ferrofed_registry::id::{EhrId, EndpointId};
use ferrofed_registry::snapshot::Node;
use http::StatusCode;
use jiff::{SignedDuration, Timestamp};
use openehr_federation::aql::Analysis;
use openehr_its::rest::generated::query::AdhocQueryExecute;

use crate::error::Code;
use crate::federation::Federation;

/// Who asked for a query, and what it invoked, as the request named them.
#[derive(Debug)]
pub(super) struct Asked {
    /// The gateway's own request id.
    pub(super) query_id: String,
    /// When the request arrived.
    pub(super) started: Instant,
    /// The stored query invoked, for a stored-query execution.
    pub(super) stored: Option<StoredRef>,
    /// The issuer that vouched for the verified caller.
    pub(super) issuer: Option<String>,
    /// The client the verified caller used.
    pub(super) client: Option<String>,
    /// The codes of the caller's purposes of use.
    pub(super) purposes: Vec<String>,
    /// The overall budget, in milliseconds.
    pub(super) budget_ms: u64,
}

impl Asked {
    /// What `on_behalf` asked for under `outbound`, from `started`, under a
    /// budget of `budget_ms`, invoking `stored`.
    pub(super) fn of(
        on_behalf: &OnBehalfOf,
        (query_id, started): (String, Instant),
        stored: Option<StoredRef>,
        budget_ms: u64,
    ) -> Self {
        let (client, purposes) = caller_named(on_behalf);
        Self {
            query_id,
            started,
            stored,
            issuer: on_behalf.caller().map(|caller| caller.issuer().to_owned()),
            client,
            purposes,
            budget_ms,
        }
    }
}

/// The client the verified caller of `on_behalf` used, and the codes of the
/// purposes of use its token declares: what the operator's records name a
/// caller by.
pub(in crate::facade) fn caller_named(on_behalf: &OnBehalfOf) -> (Option<String>, Vec<String>) {
    let caller = on_behalf.caller();
    (
        caller.map(|caller| caller.client_id().to_owned()),
        caller.map_or_else(Vec::new, |caller| {
            caller
                .purposes()
                .iter()
                .map(|purpose| purpose.code.clone())
                .collect()
        }),
    )
}

/// What the answer to a dispatched query showed.
#[derive(Debug, Default)]
pub(super) struct Shown {
    /// The node AQL, when the record may keep it.
    aql: Option<String>,
    /// How many parameters the request bound.
    parameters: u64,
    /// Each member's answer.
    nodes: Vec<NodeAnswer>,
    /// Whether every member in scope answered (§11.4).
    complete: bool,
    /// How many rows the answer delivered.
    rows: u64,
}

impl Shown {
    /// What `answer` shows of the query `request` analysed as `analysis`,
    /// its members named by the registry of `federation`; a stored query
    /// keeps no text.
    pub(super) fn of(
        federation: &Federation,
        answer: &FederatedAnswer,
        (request, analysis, stored): (&AdhocQueryExecute, &Analysis, bool),
    ) -> Self {
        let (meta, snapshot) = (answer.federation(), federation.snapshot());
        let parameters = request
            .query_parameters
            .as_ref()
            .map_or(0, |parameters| count(parameters.len()));
        let scoped_by_uuid = match analysis {
            Analysis::Patient(_) => true,
            Analysis::Unscoped(query) => query
                .ehr_scope()
                .is_none_or(|scope| scope.parse::<EhrId>().is_ok_and(|ehr_id| ehr_id.is_uuid())),
        };
        let aql = (!stored && parameters == 0 && scoped_by_uuid).then(|| analysis.node_aql());
        let nodes = meta
            .endpoints()
            .iter()
            .map(|record| {
                let declared = record
                    .id()
                    .as_str()
                    .parse::<EndpointId>()
                    .ok()
                    .and_then(|id| snapshot.endpoint(&id));
                let organisation = declared
                    .and_then(|endpoint| snapshot.node(endpoint.node()))
                    .map(Node::organisation)
                    .map(|id| {
                        snapshot
                            .organisation(id)
                            .and_then(|organisation| organisation.name())
                            .map_or_else(|| id.to_string(), str::to_owned)
                    });
                NodeAnswer {
                    endpoint: record.id().as_str().to_owned(),
                    node: record
                        .node_id()
                        .map(str::to_owned)
                        .or_else(|| declared.map(|endpoint| endpoint.node().to_string())),
                    organisation,
                    status: record.status().as_str().to_owned(),
                    latency_ms: record.outcome().latency_ms(),
                    rows: record.row_count(),
                }
            })
            .collect();
        Self {
            aql,
            parameters,
            nodes,
            complete: meta.complete(),
            rows: 0,
        }
    }

    /// Returns what was shown, the answer having delivered `rows`.
    pub(super) fn with_rows(mut self, rows: usize) -> Self {
        self.rows = count(rows);
        self
    }
}

/// `n` as a count on the wire.
fn count(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

/// The record of the query `asked` that settled on `status`, with the
/// `code` of a refusal or a failure, showing `shown`.
pub(super) fn record(
    asked: Asked,
    (status, code): (StatusCode, Option<Code>),
    shown: Shown,
) -> (Timestamp, QueryRecord) {
    let elapsed = asked.started.elapsed();
    let now = Timestamp::now();
    let at = SignedDuration::try_from(elapsed)
        .ok()
        .and_then(|elapsed| now.checked_sub(elapsed).ok())
        .unwrap_or(now);
    let result = if status == StatusCode::OK {
        if shown.complete {
            QueryResult::Complete
        } else {
            QueryResult::Partial
        }
    } else if status == StatusCode::GATEWAY_TIMEOUT {
        QueryResult::TimedOut
    } else if status.is_client_error() {
        QueryResult::Refused
    } else {
        QueryResult::Failed
    };
    let record = QueryRecord {
        query_id: asked.query_id,
        at: at.to_string(),
        stored: asked.stored,
        aql: shown.aql,
        parameters: shown.parameters,
        issuer: asked.issuer,
        client: asked.client,
        purposes: asked.purposes,
        status: status.as_u16(),
        code: code.map(|code| code.as_str().to_owned()),
        result,
        duration_ms: u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX),
        budget_ms: asked.budget_ms,
        rows: shown.rows,
        nodes: shown.nodes,
    };
    (at, record)
}
