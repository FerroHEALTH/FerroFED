// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The record of the federated queries a replica answered, as the operator
//! surface lists them: `GET {base}/operator/queries` and
//! `GET {base}/operator/queries/{query_id}`.
//!
//! A record names the query by the gateway's own request id, the stored
//! query by its qualified name and version, the caller by its client and its
//! purposes of use, and each member by its endpoint, node and organisation
//! with the §11.1 status, answer time and row count of its answer. It keeps
//! no patient identifier, no query parameter value and no row (§5.4.1, N33).
//! The AQL of an ad hoc query is the node AQL the gateway printed, kept only
//! when no parameter value and no `ehr_id` other than a bare UUID is written
//! in it. No specification governs the record: our own design.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::operator::{Page, PageRequest};

/// How a federated query settled, as the operator reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum QueryResult {
    /// Answered `200` with every member in scope active (§11.4).
    Complete,
    /// Answered `200` with a member in scope that did not answer (§11.4).
    Partial,
    /// Refused before any node was asked, with a `4xx` code (§11.2).
    Refused,
    /// The overall budget ran out (§11.5).
    TimedOut,
    /// Failed with any other status.
    Failed,
}

impl QueryResult {
    /// Every result, in the order a summary counts them.
    pub const ALL: [Self; 5] = [
        Self::Complete,
        Self::Partial,
        Self::Refused,
        Self::TimedOut,
        Self::Failed,
    ];

    /// The result as the wire spells it, the value the `result` filter takes.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::Partial => "partial",
            Self::Refused => "refused",
            Self::TimedOut => "timed-out",
            Self::Failed => "failed",
        }
    }
}

/// The stored query a record ran, by its qualified name and version (§12.7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredRef {
    /// The qualified query name, such as `org.example::vital_signs`.
    pub name: String,
    /// The version the gateway ran.
    pub version: String,
}

/// What one member's answer to a query showed (§11.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeAnswer {
    /// The endpoint id.
    pub endpoint: String,
    /// The node the endpoint belongs to.
    pub node: Option<String>,
    /// The organisation the registry names for the endpoint.
    pub organisation: Option<String>,
    /// The §11.1 status, as the wire spells it.
    pub status: String,
    /// The answer time in milliseconds, for a member the request left for.
    pub latency_ms: Option<u64>,
    /// How many rows the member answered.
    pub rows: Option<u64>,
}

/// One federated query a replica answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryRecord {
    /// The gateway's own request id: the id every node received.
    pub query_id: String,
    /// When the query arrived, RFC 3339.
    pub at: String,
    /// The stored query the request invoked, for a stored-query execution.
    pub stored: Option<StoredRef>,
    /// The node AQL the gateway printed for an ad hoc query, when it holds
    /// no parameter value and names no `ehr_id` but a bare UUID; `None`
    /// otherwise and for a refused query.
    pub aql: Option<String>,
    /// How many query parameters the request bound, `0` for a query refused
    /// before it was read; their values are never kept.
    pub parameters: u64,
    /// The issuer that vouched for the verified caller (`iss`).
    pub issuer: Option<String>,
    /// The client the verified caller used (`client_id`).
    pub client: Option<String>,
    /// The codes of the purposes of use the caller's token declares.
    pub purposes: Vec<String>,
    /// The HTTP status of the answer.
    pub status: u16,
    /// The stable error code of a refused or failed query (§11.2).
    pub code: Option<String>,
    /// How the query settled.
    pub result: QueryResult,
    /// How long the gateway took to answer, in milliseconds.
    pub duration_ms: u64,
    /// The overall budget the query ran under, in milliseconds (§11.5).
    pub budget_ms: u64,
    /// How many rows the answer delivered.
    pub rows: u64,
    /// Every member the answer names, in `meta.federation` order.
    pub nodes: Vec<NodeAnswer>,
}

impl QueryRecord {
    /// How many members in scope answered, and how many were in scope
    /// (§11.1 "What in scope means").
    #[must_use]
    pub fn answered(&self) -> (usize, usize) {
        let in_scope = self
            .nodes
            .iter()
            .filter(|node| !matches!(node.status.as_str(), "excluded" | "not-localized"));
        let (active, all) = in_scope.fold((0_usize, 0_usize), |(active, all), node| {
            (
                active.saturating_add(usize::from(node.status == "active")),
                all.saturating_add(1),
            )
        });
        (active, all)
    }
}

/// How many queries were recorded in one hour.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HourCount {
    /// The start of the hour, RFC 3339.
    pub hour: String,
    /// How many queries arrived in it.
    pub queries: u64,
}

/// The figures of the queries a replica answered in the last 24 hours.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuerySummary {
    /// How many queries arrived in the last 24 hours.
    pub queries: u64,
    /// How many of them settled each way, every result listed.
    pub results: BTreeMap<QueryResult, u64>,
    /// The median answer time of the recorded queries, in milliseconds.
    pub median_ms: Option<u64>,
    /// The 95th percentile answer time of the recorded queries.
    pub p95_ms: Option<u64>,
    /// The queries per hour, 24 hours, oldest first, the current hour last.
    pub hourly: Vec<HourCount>,
    /// The runs of each stored query among the recorded queries, by its
    /// qualified name, every version counted together.
    pub stored: BTreeMap<String, u64>,
    /// The recorded queries of each token issuer, by its `iss`.
    pub issuers: BTreeMap<String, u64>,
}

/// Which records `GET {base}/operator/queries` lists.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QueryFilter {
    /// Only records that settled this way.
    pub result: Option<QueryResult>,
    /// Only records whose query id, stored query name, client or purposes of
    /// use hold this text, in any case.
    pub search: Option<String>,
    /// Only records whose answers name this node, by its registry id.
    pub node: Option<String>,
}

impl QueryFilter {
    /// Whether `record` is listed under this filter.
    #[must_use]
    pub fn admits(&self, record: &QueryRecord) -> bool {
        let result = self.result.is_none_or(|result| record.result == result);
        let search = self.search.as_deref().is_none_or(|text| {
            let text = text.to_lowercase();
            let stored = record.stored.as_ref().map(|stored| stored.name.as_str());
            [
                Some(record.query_id.as_str()),
                stored,
                record.client.as_deref(),
            ]
            .into_iter()
            .flatten()
            .chain(record.purposes.iter().map(String::as_str))
            .any(|held| held.to_lowercase().contains(&text))
        });
        let node = self.node.as_deref().is_none_or(|node| {
            record
                .nodes
                .iter()
                .any(|answer| answer.node.as_deref() == Some(node))
        });
        result && search && node
    }
}

/// The query string of `GET {base}/operator/queries`: a page and a filter,
/// each member optional.
// NOTE: no specification governs this: our own design; the members are flat, because a
// flattened page would read its numbers from a query string as text and refuse them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct QueryListRequest {
    /// How many records to skip.
    pub offset: u64,
    /// How many records to answer, at most [`MAX_PAGE`](crate::operator::MAX_PAGE).
    pub limit: u64,
    /// Only records that settled this way.
    pub result: Option<QueryResult>,
    /// Only records whose query id, stored query name, client or purposes of
    /// use hold this text, in any case.
    pub search: Option<String>,
    /// Only records whose answers name this node, by its registry id.
    pub node: Option<String>,
}

impl Default for QueryListRequest {
    fn default() -> Self {
        let page = PageRequest::default();
        Self {
            offset: page.offset,
            limit: page.limit,
            result: None,
            search: None,
            node: None,
        }
    }
}

impl QueryListRequest {
    /// The page the request asks for.
    #[must_use]
    pub const fn page(&self) -> PageRequest {
        PageRequest {
            offset: self.offset,
            limit: self.limit,
        }
    }

    /// The filter the request asks for.
    #[must_use]
    pub fn filter(&self) -> QueryFilter {
        QueryFilter {
            result: self.result,
            search: self.search.clone().filter(|text| !text.is_empty()),
            node: self.node.clone().filter(|node| !node.is_empty()),
        }
    }
}

/// The body of `GET {base}/operator/queries`: one page of the records,
/// newest first, and the figures of the last 24 hours.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryLog {
    /// The page of records the filter admits.
    #[serde(flatten)]
    pub page: Page<QueryRecord>,
    /// The figures of every query of the last 24 hours, unfiltered.
    pub summary: QuerySummary,
}

/// The body of `GET {base}/operator/queries/{query_id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryDetail {
    /// The record.
    #[serde(flatten)]
    pub query: QueryRecord,
    /// The replica that answered the query and holds its record.
    pub replica: String,
}

#[cfg(test)]
mod tests {
    use super::{NodeAnswer, QueryFilter, QueryRecord, QueryResult, StoredRef};

    #[test]
    fn a_result_spells_itself_as_serde_does() {
        for result in QueryResult::ALL {
            let wire = serde_json::to_value(result).expect("a result serializes");
            assert_eq!(Some(result.as_str()), wire.as_str(), "{result:?}");
        }
    }

    fn node(status: &str) -> NodeAnswer {
        NodeAnswer {
            endpoint: format!("{status}-pub"),
            node: None,
            organisation: None,
            status: status.to_owned(),
            latency_ms: None,
            rows: None,
        }
    }

    fn record() -> QueryRecord {
        QueryRecord {
            query_id: "3f0a".to_owned(),
            at: "2026-12-19T10:44:00Z".to_owned(),
            stored: Some(StoredRef {
                name: "org.example::vital_signs".to_owned(),
                version: "1.2.0".to_owned(),
            }),
            aql: None,
            parameters: 1,
            issuer: Some("https://smart.example.org".to_owned()),
            client: Some("epd".to_owned()),
            purposes: vec!["TREAT".to_owned()],
            status: 200,
            code: None,
            result: QueryResult::Partial,
            duration_ms: 1840,
            budget_ms: 5000,
            rows: 6,
            nodes: vec![
                node("active"),
                node("time-out"),
                node("excluded"),
                node("active"),
            ],
        }
    }

    #[test]
    fn answered_counts_the_active_members_among_those_in_scope() {
        assert_eq!((2, 3), record().answered());
    }

    #[test]
    fn a_filter_admits_by_result_and_by_id_or_stored_name() {
        let record = record();
        assert!(QueryFilter::default().admits(&record));
        let partial = QueryFilter {
            result: Some(QueryResult::Partial),
            search: Some("vital".to_owned()),
            ..QueryFilter::default()
        };
        assert!(partial.admits(&record));
        let complete = QueryFilter {
            result: Some(QueryResult::Complete),
            ..QueryFilter::default()
        };
        assert!(!complete.admits(&record));
        let other = QueryFilter {
            search: Some("medication".to_owned()),
            ..QueryFilter::default()
        };
        assert!(!other.admits(&record));
    }

    #[test]
    fn a_search_finds_a_record_by_its_id_stored_query_client_and_purpose_in_any_case() {
        let record = record();
        let asked = |text: &str| QueryFilter {
            search: Some(text.to_owned()),
            ..QueryFilter::default()
        };
        for text in ["3F0A", "Vital_Signs", "EPD", "treat"] {
            assert!(asked(text).admits(&record), "{text}");
        }
        for text in ["smart.example.org", "active-pub", "body-invalid"] {
            assert!(!asked(text).admits(&record), "{text} is not searched");
        }
    }

    #[test]
    fn a_filter_by_node_admits_a_record_whose_answers_name_it() {
        let mut record = record();
        if let Some(answer) = record.nodes.first_mut() {
            answer.node = Some("node-a".to_owned());
        }
        let asked = |node: &str| QueryFilter {
            node: Some(node.to_owned()),
            ..QueryFilter::default()
        };
        assert!(asked("node-a").admits(&record));
        assert!(!asked("node-b").admits(&record), "a node no answer names");
        assert!(!asked("node").admits(&record), "a node id is matched whole");
    }

    #[test]
    fn a_result_is_written_in_kebab_case() {
        let text = serde_json::to_string(&QueryResult::TimedOut).expect("a result");
        assert_eq!(r#""timed-out""#, text);
    }
}
