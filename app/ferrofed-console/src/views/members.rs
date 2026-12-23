// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The organisations and their nodes as the Federation pages draw them.
//!
//! A node is read from the gateway's node report
//! (`GET {base}/operator/nodes`): its organisation, its state, its answer
//! times and each endpoint, with the node's `system_id` and product from
//! the self-description (`OPTIONS {base}/`, §7a.2, N30). An organisation is
//! the sum of its nodes. Every id is a routing id of the registry, never a
//! patient identifier (§5.4.1, N33). No specification governs the console's
//! model: our own design.

use std::collections::BTreeMap;

use ferrofed_operator_api::nodes::{
    EndpointTimes, Hour, LastAnswer, NodeReport, NodeTimes, Percentiles, ProbeReport,
};
use openehr_federation::options::OptionsRoot;
use serde::{Deserialize, Serialize};

use crate::federation::Health;

/// The median and 95th percentile answer times, in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Times {
    /// The median.
    pub p50_ms: u64,
    /// The 95th percentile.
    pub p95_ms: u64,
}

impl From<Percentiles> for Times {
    fn from(times: Percentiles) -> Self {
        Self {
            p50_ms: times.p50_ms,
            p95_ms: times.p95_ms,
        }
    }
}

/// The last answer: when it came, RFC 3339, and how long it took.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Answered {
    /// When it came.
    pub at: String,
    /// How long it took, in milliseconds.
    pub latency_ms: u64,
}

impl From<LastAnswer> for Answered {
    fn from(answer: LastAnswer) -> Self {
        Self {
            at: answer.at.to_string(),
            latency_ms: answer.latency_ms,
        }
    }
}

/// One hour of the answer-time chart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Point {
    /// When the hour starts, RFC 3339.
    pub start: String,
    /// The requests answered in it.
    pub answered: u64,
    /// The requests that got no answer in it.
    pub unanswered: u64,
    /// The mean time of its answers, in milliseconds.
    pub mean_ms: Option<u64>,
    /// The longest of its answers, in milliseconds.
    pub max_ms: Option<u64>,
}

/// Whether the gateway asks a member: every endpoint in service, some, or
/// none (§11.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Membership {
    /// Every endpoint is in service.
    Active,
    /// Some endpoints are suspended.
    Partial,
    /// Every endpoint is suspended, so no query asks it.
    Suspended,
}

impl Membership {
    /// The membership of a member whose endpoints are `suspended`, one flag
    /// each.
    pub(crate) fn of(suspended: impl IntoIterator<Item = bool>) -> Self {
        let (mut held, mut out) = (0_usize, 0_usize);
        for flag in suspended {
            held = held.saturating_add(1);
            out = out.saturating_add(usize::from(flag));
        }
        match out {
            0 => Self::Active,
            out if out == held => Self::Suspended,
            _ => Self::Partial,
        }
    }
}

/// One endpoint of a node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EndpointRow {
    /// The `endpoint_id`.
    pub id: String,
    /// Its state; a suspended endpoint is excluded.
    pub health: Health,
    /// Its answer times, where it answered.
    pub times: Option<Times>,
    /// Its last answer.
    pub last_answer: Option<Answered>,
    /// Its base URL, as the self-description names it.
    pub url: Option<String>,
}

/// One node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeRow {
    /// The `node_id`.
    pub id: String,
    /// The id of the organisation that runs it.
    pub organisation: String,
    /// That organisation's display name, where the registry gives one.
    pub organisation_name: Option<String>,
    /// The node's openEHR `system_id`, where the self-description names it.
    pub system_id: Option<String>,
    /// Its CDR product (§9.5, N40).
    pub product: Option<String>,
    /// Its CDR product version (§9.5, N40).
    pub version: Option<String>,
    /// Its state: the worst of its endpoints that take part.
    pub health: Health,
    /// Its answer times over every endpoint.
    pub times: Option<Times>,
    /// Its last answer.
    pub last_answer: Option<Answered>,
    /// Whether the gateway asks it.
    pub membership: Membership,
    /// Its endpoints, by id.
    pub endpoints: Vec<EndpointRow>,
    /// Its answers per hour over the last 24 hours.
    pub series: Vec<Point>,
}

/// One organisation and the sum of its nodes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrganisationRow {
    /// The organisation's id.
    pub id: String,
    /// Its display name, where the registry gives one.
    pub name: Option<String>,
    /// Its state: the worst of its nodes.
    pub health: Health,
    /// Its nodes, by id.
    pub nodes: Vec<String>,
    /// Its answer times over every endpoint of its nodes, which the gateway
    /// takes over their samples together.
    pub times: Option<Times>,
    /// Whether the gateway asks it.
    pub membership: Membership,
    /// Its answers per hour over the last 24 hours.
    pub series: Vec<Point>,
}

/// The organisations and nodes of the federation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Members {
    /// The organisations, by id.
    pub organisations: Vec<OrganisationRow>,
    /// The nodes, worst first and then by id.
    pub nodes: Vec<NodeRow>,
    /// The replica whose observations the states and times are.
    pub replica: String,
}

impl Members {
    /// The members of `report`, each node named as `description` names it.
    #[must_use]
    pub fn of(description: &OptionsRoot, report: NodeReport) -> Self {
        let mut nodes: Vec<NodeRow> = report
            .nodes
            .into_iter()
            .map(|node| NodeRow::of(description, node))
            .collect();
        let mut held: BTreeMap<String, Vec<&NodeRow>> = BTreeMap::new();
        for node in &nodes {
            held.entry(node.organisation.clone())
                .or_default()
                .push(node);
        }
        let organisations = held
            .into_iter()
            .map(|(id, nodes)| OrganisationRow {
                name: nodes.iter().find_map(|node| node.organisation_name.clone()),
                health: Health::worst(nodes.iter().map(|node| node.health)),
                nodes: nodes.iter().map(|node| node.id.clone()).collect(),
                times: report
                    .organisations
                    .iter()
                    .find(|timed| timed.organisation == id)
                    .and_then(|timed| timed.times)
                    .map(Times::from),
                membership: Membership::of(nodes.iter().flat_map(|node| {
                    node.endpoints
                        .iter()
                        .map(|endpoint| endpoint.health == Health::Excluded)
                })),
                series: summed(
                    nodes
                        .iter()
                        .flat_map(|node| node.series.iter().map(Summed::from)),
                ),
                id,
            })
            .collect();
        nodes.sort_by(|a, b| {
            b.health
                .rank()
                .cmp(&a.health.rank())
                .then_with(|| a.id.cmp(&b.id))
        });
        Self {
            organisations,
            nodes,
            replica: report.replica,
        }
    }

    /// The organisation `id` with its nodes, `None` for one the federation
    /// does not hold.
    #[must_use]
    pub fn organisation(self, id: &str) -> Option<(OrganisationRow, Vec<NodeRow>)> {
        let organisation = self
            .organisations
            .into_iter()
            .find(|organisation| organisation.id == id)?;
        let nodes = self
            .nodes
            .into_iter()
            .filter(|node| node.organisation == id)
            .collect();
        Some((organisation, nodes))
    }

    /// The node `id`, `None` for one the federation does not hold.
    #[must_use]
    pub fn node(self, id: &str) -> Option<NodeRow> {
        self.nodes.into_iter().find(|node| node.id == id)
    }
}

impl NodeRow {
    /// The row of `node`, its `system_id` and product as `description`
    /// names them on any of its endpoints.
    fn of(description: &OptionsRoot, node: NodeTimes) -> Self {
        let described = description
            .endpoints
            .iter()
            .find(|endpoint| endpoint.node_id.as_deref() == Some(node.node.as_str()));
        let series = summed(node.endpoints.iter().flat_map(|endpoint| {
            endpoint
                .series
                .iter()
                .map(|hour| Summed::from(&Point::from(hour)))
        }));
        let endpoints: Vec<EndpointRow> = node
            .endpoints
            .into_iter()
            .map(|endpoint| {
                let mut row = EndpointRow::from(endpoint);
                row.url = description
                    .endpoints
                    .iter()
                    .find(|described| described.id.as_str() == row.id)
                    .and_then(|described| described.url.as_ref())
                    .map(ToString::to_string);
                row
            })
            .collect();
        Self {
            membership: Membership::of(
                endpoints
                    .iter()
                    .map(|endpoint| endpoint.health == Health::Excluded),
            ),
            health: Health::worst(endpoints.iter().map(|endpoint| endpoint.health)),
            system_id: described.and_then(|endpoint| endpoint.system_id.clone()),
            product: described.and_then(|endpoint| endpoint.product.clone()),
            version: described.and_then(|endpoint| endpoint.version.clone()),
            times: node.times.map(Times::from),
            last_answer: node.last_answer.map(Answered::from),
            id: node.node,
            organisation: node.organisation,
            organisation_name: node.organisation_name,
            endpoints,
            series,
        }
    }
}

impl From<EndpointTimes> for EndpointRow {
    fn from(endpoint: EndpointTimes) -> Self {
        Self {
            health: if endpoint.suspended {
                Health::Excluded
            } else {
                Health::of(Some(endpoint.state))
            },
            times: endpoint.times.map(Times::from),
            last_answer: endpoint.last_answer.map(Answered::from),
            url: None,
            id: endpoint.endpoint,
        }
    }
}

/// One hour of one series, its mean kept as the sum of its answer times.
struct Summed {
    start: String,
    answered: u64,
    unanswered: u64,
    total_ms: u64,
    max_ms: Option<u64>,
}

impl From<&Hour> for Point {
    fn from(hour: &Hour) -> Self {
        Self {
            start: hour.start.to_string(),
            answered: hour.answered,
            unanswered: hour.unanswered,
            mean_ms: hour.mean_ms,
            max_ms: hour.max_ms,
        }
    }
}

impl From<&Point> for Summed {
    fn from(point: &Point) -> Self {
        Self {
            start: point.start.clone(),
            answered: point.answered,
            unanswered: point.unanswered,
            total_ms: point.mean_ms.unwrap_or(0).saturating_mul(point.answered),
            max_ms: point.max_ms,
        }
    }
}

/// The hours of several series added up by their start, oldest first.
fn summed(hours: impl IntoIterator<Item = Summed>) -> Vec<Point> {
    let mut by_start: BTreeMap<String, Summed> = BTreeMap::new();
    for hour in hours {
        match by_start.get_mut(&hour.start) {
            Some(sum) => {
                sum.answered = sum.answered.saturating_add(hour.answered);
                sum.unanswered = sum.unanswered.saturating_add(hour.unanswered);
                sum.total_ms = sum.total_ms.saturating_add(hour.total_ms);
                sum.max_ms = sum.max_ms.max(hour.max_ms);
            }
            None => {
                by_start.insert(hour.start.clone(), hour);
            }
        }
    }
    by_start
        .into_values()
        .map(|sum| Point {
            mean_ms: sum.total_ms.checked_div(sum.answered),
            start: sum.start,
            answered: sum.answered,
            unanswered: sum.unanswered,
            max_ms: sum.max_ms,
        })
        .collect()
}

/// What a probe of one node showed, as its toast says it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Probed {
    /// The node probed.
    pub node: String,
    /// The worst state its endpoints showed.
    pub health: Health,
    /// The longest time an endpoint took, in milliseconds.
    pub latency_ms: Option<u64>,
    /// The status of the first endpoint that answered with an error.
    pub status: Option<u16>,
}

impl From<ProbeReport> for Probed {
    fn from(report: ProbeReport) -> Self {
        Self {
            health: Health::worst(
                report
                    .endpoints
                    .iter()
                    .map(|endpoint| Health::of(Some(endpoint.state))),
            ),
            latency_ms: report
                .endpoints
                .iter()
                .map(|endpoint| endpoint.latency_ms)
                .max(),
            status: report
                .endpoints
                .iter()
                .filter_map(|endpoint| endpoint.status)
                .find(|status| *status >= 400),
            node: report.node,
        }
    }
}
