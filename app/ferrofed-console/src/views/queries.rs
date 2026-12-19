// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Queries pages' props: the query log, a query's detail, the query
//! console and its answer, and the Dashboard's query figures.
//!
//! A row of the log is built from the gateway's query record, which keeps
//! no patient identifier, no parameter value and no row (§5.4.1, N33). The
//! console's answer is the result set the operator asked for as
//! themselves, drawn on the page that ran it and kept nowhere else. No
//! specification governs these views: our own design.

use std::collections::BTreeMap;

use ferrofed_operator_api::query::{
    HourCount, NodeAnswer, QueryDetail, QueryLog, QueryRecord, QueryResult, QuerySummary,
};
use openehr_federation::envelope;
use openehr_federation::options::OptionsRoot;
use serde::Serialize;

use crate::gateway::{QueryId, Ran};

/// One query as the log and the Dashboard list it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryRow {
    /// The gateway's id of the query.
    pub id: String,
    /// When it arrived, RFC 3339.
    pub at: String,
    /// The stored query it ran, as `name` and `version`.
    pub stored: Option<Stored>,
    /// The node AQL the gateway kept, when it kept one.
    pub aql: Option<String>,
    /// The client that asked.
    pub client: Option<String>,
    /// The purposes of use the client declared.
    pub purposes: Vec<String>,
    /// How it ended.
    pub result: QueryResult,
    /// The in-scope endpoints that answered.
    pub answered: usize,
    /// The in-scope endpoints.
    pub in_scope: usize,
    /// How long it took, in milliseconds.
    pub duration_ms: u64,
    /// The rows it answered.
    pub rows: u64,
}

/// A stored query by its qualified name and version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Stored {
    /// Its qualified name.
    pub name: String,
    /// Its version.
    pub version: String,
}

impl From<&QueryRecord> for QueryRow {
    fn from(record: &QueryRecord) -> Self {
        let (answered, in_scope) = record.answered();
        Self {
            id: record.query_id.clone(),
            at: record.at.clone(),
            stored: record.stored.as_ref().map(|stored| Stored {
                name: stored.name.clone(),
                version: stored.version.clone(),
            }),
            aql: record.aql.clone(),
            client: record.client.clone(),
            purposes: record.purposes.clone(),
            result: record.result,
            answered,
            in_scope,
            duration_ms: record.duration_ms,
            rows: record.rows,
        }
    }
}

/// The figures of the record's last day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// The queries it holds.
    pub queries: u64,
    /// How many ended in each result, every result named.
    pub results: BTreeMap<QueryResult, u64>,
    /// The median answer time, in milliseconds.
    pub median_ms: Option<u64>,
    /// The 95th percentile answer time, in milliseconds.
    pub p95_ms: Option<u64>,
    /// The queries of each hour, oldest first.
    pub hourly: Vec<Hour>,
}

/// The queries of one hour.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hour {
    /// The hour, RFC 3339.
    pub hour: String,
    /// The queries that arrived in it.
    pub queries: u64,
}

impl From<&QuerySummary> for Summary {
    fn from(summary: &QuerySummary) -> Self {
        let results = QueryResult::ALL
            .into_iter()
            .map(|result| {
                let count = summary.results.get(&result).copied().unwrap_or(0);
                (result, count)
            })
            .collect();
        Self {
            queries: summary.queries,
            results,
            median_ms: summary.median_ms,
            p95_ms: summary.p95_ms,
            hourly: summary
                .hourly
                .iter()
                .map(|HourCount { hour, queries }| Hour {
                    hour: hour.clone(),
                    queries: *queries,
                })
                .collect(),
        }
    }
}

/// One page of the query log with the figures of its last day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Log {
    /// The page's rows, newest first.
    pub rows: Vec<QueryRow>,
    /// How many records the filter admits.
    pub total: u64,
    /// The figures of the record's last day.
    pub summary: Summary,
    /// The replica that answered.
    pub replica: Option<String>,
}

impl From<QueryLog> for Log {
    fn from(log: QueryLog) -> Self {
        Self {
            rows: log.page.items.iter().map(QueryRow::from).collect(),
            total: log.page.total,
            summary: Summary::from(&log.summary),
            replica: log.page.replica,
        }
    }
}

/// One member's part in a query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NodePart {
    /// The endpoint asked.
    pub endpoint: String,
    /// Its node.
    pub node: Option<String>,
    /// Its organisation.
    pub organisation: Option<String>,
    /// The §11.1 status of its answer.
    pub status: String,
    /// How long it took, in milliseconds, when a request went out.
    pub latency_ms: Option<u64>,
    /// The rows it answered.
    pub rows: Option<u64>,
}

impl From<&NodeAnswer> for NodePart {
    fn from(answer: &NodeAnswer) -> Self {
        Self {
            endpoint: answer.endpoint.clone(),
            node: answer.node.clone(),
            organisation: answer.organisation.clone(),
            status: answer.status.clone(),
            latency_ms: answer.latency_ms,
            rows: answer.rows,
        }
    }
}

/// One query's record in full.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
    /// The query as the log lists it.
    pub query: QueryRow,
    /// The HTTP status the gateway answered with.
    pub status: u16,
    /// The error code of a refusal.
    pub code: Option<String>,
    /// How many query parameters it bound.
    pub parameters: u64,
    /// The overall budget, in milliseconds.
    pub budget_ms: u64,
    /// Each member's part, in the order the gateway reported them.
    pub nodes: Vec<NodePart>,
    /// The replica that answered.
    pub replica: String,
}

impl From<QueryDetail> for Detail {
    fn from(detail: QueryDetail) -> Self {
        let record = &detail.query;
        Self {
            query: QueryRow::from(record),
            status: record.status,
            code: record.code.clone(),
            parameters: record.parameters,
            budget_ms: record.budget_ms,
            nodes: record.nodes.iter().map(NodePart::from).collect(),
            replica: detail.replica,
        }
    }
}

/// The Dashboard's query figures and its recent queries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Figures {
    /// The figures of the record's last day.
    pub summary: Summary,
    /// The newest queries.
    pub recent: Vec<QueryRow>,
}

impl From<QueryLog> for Figures {
    fn from(log: QueryLog) -> Self {
        Self {
            summary: Summary::from(&log.summary),
            recent: log.page.items.iter().map(QueryRow::from).collect(),
        }
    }
}

/// What the query console offers: the endpoints a request may name, the
/// dedup modes it may select and whether it may opt into best effort, as
/// the gateway describes itself (§7a.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Choices {
    /// The member endpoints, each with its organisation.
    pub endpoints: Vec<Choice>,
    /// The dedup modes the gateway offers.
    pub dedup: Vec<String>,
    /// Whether the gateway offers best-effort completion.
    pub best_effort: bool,
    /// The overall budget of a query, in milliseconds.
    pub budget_ms: u64,
}

/// One endpoint a request may name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Choice {
    /// The endpoint.
    pub id: String,
    /// Its organisation.
    pub organisation: String,
}

impl From<&OptionsRoot> for Choices {
    fn from(description: &OptionsRoot) -> Self {
        Self {
            endpoints: description
                .endpoints
                .iter()
                .filter(|endpoint| endpoint.status.as_str() == "active")
                .map(|endpoint| Choice {
                    id: endpoint.id.to_string(),
                    organisation: endpoint.organisation.clone(),
                })
                .collect(),
            dedup: description.federation.dedup.modes.as_slice().to_vec(),
            best_effort: description.federation.completeness.best_effort(),
            budget_ms: description.federation.timeout.overall_ms,
        }
    }
}

/// The answer the console drew for a query the operator ran.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Answered {
    /// The id the gateway's record keeps it under.
    pub query_id: Option<QueryId>,
    /// Whether every in-scope endpoint answered (§11.4, N37).
    pub complete: bool,
    /// The result set's column names.
    pub columns: Vec<String>,
    /// The rows, as the gateway answered them.
    #[expect(
        clippy::disallowed_types,
        reason = "the result cells: an AQL row holds any JSON value (ITS-REST ResultSetRow)"
    )]
    pub rows: Vec<Vec<serde_json::Value>>,
    /// Each member's part, in the order of `meta.federation.endpoints`.
    pub nodes: Vec<NodePart>,
    /// The rows dedup removed, when the gateway reported it.
    pub suppressed: Option<u64>,
    /// The answer as the gateway sent it, indented.
    pub raw: String,
}

impl Answered {
    /// The answer `ran` carries, `None` when its body is no federated
    /// result set (ITS-REST `ResultSet` with `meta.federation`, §9.1).
    #[must_use]
    pub fn of(ran: Ran) -> Option<Self> {
        let result_set = ran.body;
        let raw = serde_json::to_string_pretty(&result_set).ok()?;
        // NOTE: §9.1: a federated answer carries `meta.federation`, so a body
        // without one is unreadable here, never an answer with no members.
        let federation = envelope::read(result_set.meta.as_ref()?).ok()?;
        let nodes = federation
            .endpoints()
            .iter()
            .map(|outcome| NodePart {
                endpoint: outcome.id().as_str().to_owned(),
                node: outcome.node_id().map(str::to_owned),
                organisation: outcome.organisation().map(str::to_owned),
                status: outcome.status().as_str().to_owned(),
                latency_ms: outcome.outcome().latency_ms(),
                rows: outcome.row_count(),
            })
            .collect();
        Some(Self {
            query_id: ran.query_id,
            complete: federation.complete(),
            columns: result_set
                .columns
                .unwrap_or_default()
                .into_iter()
                .map(|column| column.name)
                .collect(),
            rows: result_set.rows,
            nodes,
            suppressed: federation.dedup().and_then(|dedup| dedup.suppressed_rows),
            raw,
        })
    }
}
