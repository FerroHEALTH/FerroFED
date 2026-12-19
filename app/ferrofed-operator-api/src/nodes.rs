// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The bodies of `GET {base}/operator/nodes`, each member node's answer
//! times, and of the operator's probe of a node on the admin listener,
//! which the gateway writes and the operator console reads.
//!
//! A node is named by its registry id and each of its endpoints by theirs,
//! with the last state the replica observed, the median and the 95th
//! percentile of its recent answer times, when it last answered and an
//! hourly series over the last 24 hours. An organisation is named by
//! its registry id with the percentiles of all its nodes together. Nothing
//! else: no request, no
//! patient identifier and no credential. No specification governs the
//! operator surface: our own design.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::health::Observed;

/// How many hours [`EndpointTimes::series`] reaches back.
pub const SERIES_HOURS: usize = 24;

/// The body of `GET {base}/operator/nodes`: every member node of the
/// registry, in id order, as one replica observed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeReport {
    /// The replica whose observations these are: each process times its
    /// own requests.
    pub replica: String,
    /// Every organisation of the registry, in id order, with the answer
    /// times of all its nodes together; empty when the gateway runs without
    /// a registry.
    pub organisations: Vec<OrganisationTimes>,
    /// Every member node, in id order; empty when the gateway runs without
    /// a registry.
    pub nodes: Vec<NodeTimes>,
}

/// One organisation and the answer times of its nodes taken together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganisationTimes {
    /// The organisation's registry id.
    pub organisation: String,
    /// The answer times over the recent requests to every endpoint of its
    /// nodes together, absent before any: percentiles of the nodes cannot
    /// be combined, so they are taken over the samples.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub times: Option<Percentiles>,
}

/// One member node and the answer times of its endpoints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeTimes {
    /// The node's registry id.
    pub node: String,
    /// The registry id of the organisation that runs it.
    pub organisation: String,
    /// The display name of that organisation, absent when the registry
    /// gives it none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub organisation_name: Option<String>,
    /// The node's own state: the worst state of its endpoints, `unknown`
    /// when no endpoint has been asked.
    pub state: Observed,
    /// The answer times over the recent requests to all its endpoints
    /// together, absent before any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub times: Option<Percentiles>,
    /// When any of its endpoints last answered, absent before any did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_answer: Option<LastAnswer>,
    /// Each of its endpoints, in id order.
    pub endpoints: Vec<EndpointTimes>,
}

/// One endpoint of a member node and its answer times.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EndpointTimes {
    /// The endpoint's registry id.
    pub endpoint: String,
    /// Whether the registry holds the endpoint suspended, so no request is
    /// sent to it (§11.1).
    pub suspended: bool,
    /// The last state the replica observed of it.
    pub state: Observed,
    /// The answer times over its recent requests, absent before any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub times: Option<Percentiles>,
    /// When it last answered, absent before it did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_answer: Option<LastAnswer>,
    /// One entry per hour of the last [`SERIES_HOURS`] in which the replica
    /// sent it a request, oldest first; an hour with none has no entry.
    pub series: Vec<Hour>,
}

/// The median and the 95th percentile of recent answer times, in whole
/// milliseconds, by the nearest-rank method, so each is an observed time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Percentiles {
    /// The median.
    pub p50_ms: u64,
    /// The 95th percentile.
    pub p95_ms: u64,
}

/// The last answer a node or an endpoint gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LastAnswer {
    /// When the answer arrived.
    #[serde(with = "crate::instant")]
    pub at: Timestamp,
    /// How long the request took, in milliseconds.
    pub latency_ms: u64,
}

/// The requests one endpoint was sent in one hour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hour {
    /// The start of the hour.
    #[serde(with = "crate::instant")]
    pub start: Timestamp,
    /// The requests the endpoint answered.
    pub answered: u64,
    /// The requests it gave no answer to: offline or out of time.
    pub unanswered: u64,
    /// The mean time of the answered requests in milliseconds, absent when
    /// none was answered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mean_ms: Option<u64>,
    /// The longest time of the answered requests in milliseconds, absent
    /// when none was answered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_ms: Option<u64>,
}

/// The body of the operator's probe of a node,
/// `POST /admin/nodes/{node_id}/probe`: what each endpoint the probe asked
/// made of its `OPTIONS`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProbeReport {
    /// The replica that probed: the observed states are its own.
    pub replica: String,
    /// The node's registry id.
    pub node: String,
    /// Each endpoint the probe asked, in id order; a suspended endpoint is
    /// never asked (§11.1).
    pub endpoints: Vec<ProbedEndpoint>,
}

/// What one endpoint made of the probe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProbedEndpoint {
    /// The endpoint's registry id.
    pub endpoint: String,
    /// The state the probe observed: `up` for an answer below `500`,
    /// `failing` for a `5xx`, `down` for no answer, and `unknown` when the
    /// request never left the gateway.
    pub state: Observed,
    /// The HTTP status the node answered with, absent when it gave none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    /// How long the probe took, in milliseconds.
    pub latency_ms: u64,
}

#[cfg(test)]
mod tests {
    use jiff::Timestamp;

    use super::{
        EndpointTimes, Hour, LastAnswer, NodeReport, NodeTimes, OrganisationTimes, Percentiles,
        ProbeReport, ProbedEndpoint,
    };
    use crate::health::Observed;

    fn at(text: &str) -> Timestamp {
        text.parse().expect("an RFC 3339 instant")
    }

    #[test]
    fn a_node_report_reads_back_as_it_was_written() {
        let times = Some(Percentiles {
            p50_ms: 110,
            p95_ms: 240,
        });
        let last_answer = Some(LastAnswer {
            at: at("2026-12-19T09:41:00Z"),
            latency_ms: 120,
        });
        let report = NodeReport {
            replica: "replica-a".to_owned(),
            organisations: vec![OrganisationTimes {
                organisation: "org-a".to_owned(),
                times,
            }],
            nodes: vec![NodeTimes {
                node: "node-a".to_owned(),
                organisation: "org-a".to_owned(),
                organisation_name: None,
                state: Observed::Up,
                times,
                last_answer,
                endpoints: vec![EndpointTimes {
                    endpoint: "node-a-pub".to_owned(),
                    suspended: false,
                    state: Observed::Up,
                    times,
                    last_answer,
                    series: vec![Hour {
                        start: at("2026-12-19T09:00:00Z"),
                        answered: 3,
                        unanswered: 1,
                        mean_ms: Some(150),
                        max_ms: Some(240),
                    }],
                }],
            }],
        };
        let text = serde_json::to_string(&report).expect("a report serializes");
        assert!(
            text.contains(r#""start":"2026-12-19T09:00:00Z","answered":3,"unanswered":1"#),
            "{text}"
        );
        let read: NodeReport = serde_json::from_str(&text).expect("a report reads");
        assert_eq!(report, read);
    }

    #[test]
    fn a_node_never_asked_carries_no_times() {
        let node = NodeTimes {
            node: "node-a".to_owned(),
            organisation: "org-a".to_owned(),
            organisation_name: None,
            state: Observed::Unknown,
            times: None,
            last_answer: None,
            endpoints: Vec::new(),
        };
        assert_eq!(
            r#"{"node":"node-a","organisation":"org-a","state":"unknown","endpoints":[]}"#,
            serde_json::to_string(&node).expect("a node serializes")
        );
    }

    #[test]
    fn a_probe_without_an_answer_carries_no_status() {
        let report = ProbeReport {
            replica: "replica-a".to_owned(),
            node: "node-a".to_owned(),
            endpoints: vec![ProbedEndpoint {
                endpoint: "node-a-pub".to_owned(),
                state: Observed::Down,
                status: None,
                latency_ms: 2000,
            }],
        };
        let text = serde_json::to_string(&report).expect("a probe serializes");
        assert_eq!(
            r#"{"replica":"replica-a","node":"node-a","endpoints":[{"endpoint":"node-a-pub","state":"down","latency_ms":2000}]}"#,
            text
        );
        let read: ProbeReport = serde_json::from_str(&text).expect("a probe reads");
        assert_eq!(report, read);
    }
}
