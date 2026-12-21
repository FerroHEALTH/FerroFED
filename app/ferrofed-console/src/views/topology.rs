// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The federation as the Topology page draws it: the callers, the gateway,
//! each organisation and its nodes with their state and answer times.
//!
//! It is the organisations and nodes of [`Members`] without the hourly
//! series the Federation pages chart, with the federation's id from the
//! self-description (`OPTIONS {base}/`, §7a.2, N30). The services the
//! gateway asks are read apart (`crate::views::services`). The callers are
//! the issuers on the trust list (`GET {base}/operator/trust`), each with
//! the queries the replica recorded for it in the last 24 hours
//! (`GET {base}/operator/queries`): an `iss` and a count, never a token, a
//! subject or a clinical value. Every id is a routing id of the registry,
//! never a patient identifier (§5.4.1, N33). No specification governs the
//! console's model: our own design.

use ferrofed_operator_api::nodes::NodeReport;
use ferrofed_operator_api::query::QuerySummary;
use ferrofed_operator_api::trust::TrustReport;
use openehr_federation::options::OptionsRoot;
use serde::Serialize;

use crate::federation::Health;
use crate::views::members::{Answered, Members, Times};
use crate::views::overview::Part;
use crate::views::trust::{Issuer, IssuerRole};

/// One caller of the gateway: an issuer whose tokens it admits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopologyCaller {
    /// Its `iss`.
    pub iss: String,
    /// What its tokens are.
    pub role: IssuerRole,
    /// Whether it is a national contact point.
    pub contact_point: bool,
    /// The queries the replica recorded for it in the last 24 hours, `None`
    /// when the query record could not be read.
    pub queries: Option<u64>,
}

impl TopologyCaller {
    /// Every issuer of `trust` as a caller, in the trust list's order, each
    /// with its count in `summary`; an issuer the summary does not name sent
    /// no query.
    #[must_use]
    pub fn all(trust: TrustReport, summary: Option<&QuerySummary>) -> Vec<Self> {
        trust
            .issuers
            .into_iter()
            .map(|issuer| {
                let issuer = Issuer::from(issuer);
                let queries =
                    summary.map(|summary| summary.issuers.get(&issuer.iss).copied().unwrap_or(0));
                Self {
                    iss: issuer.iss,
                    role: issuer.role,
                    contact_point: issuer.contact_point,
                    queries,
                }
            })
            .collect()
    }
}

/// One node of the graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopologyNode {
    /// The `node_id`.
    pub id: String,
    /// Its state.
    pub health: Health,
    /// Its answer times over recent requests.
    pub times: Option<Times>,
    /// When it last answered.
    pub last_answer: Option<Answered>,
}

/// One organisation of the graph and its nodes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopologyOrganisation {
    /// The organisation's id.
    pub id: String,
    /// Its name, where the report names one.
    pub name: Option<String>,
    /// Its state: the worst of its nodes.
    pub health: Health,
    /// Its answer times over recent requests.
    pub times: Option<Times>,
    /// Its nodes, by id.
    pub nodes: Vec<TopologyNode>,
}

/// The federation the Topology page draws.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Topology {
    /// The federation's own id, which names the gateway.
    pub federation: String,
    /// The callers, read on their own from the trust list.
    pub callers: Part<Vec<TopologyCaller>>,
    /// The gateway's answer times over the queries of the last 24 hours,
    /// `None` when the query record is unread or holds no timed query.
    pub times: Option<Times>,
    /// The replica whose observations the states are.
    pub replica: String,
    /// The organisations, by id.
    pub organisations: Vec<TopologyOrganisation>,
}

impl Topology {
    /// The topology of `report` with its `callers` and the gateway's
    /// `times`, each node named as `description` names it.
    #[must_use]
    pub fn of(
        description: &OptionsRoot,
        report: NodeReport,
        callers: Part<Vec<TopologyCaller>>,
        times: Option<Times>,
    ) -> Self {
        let members = Members::of(description, report);
        let organisations = members
            .organisations
            .into_iter()
            .map(|organisation| {
                let mut nodes: Vec<TopologyNode> = members
                    .nodes
                    .iter()
                    .filter(|node| node.organisation == organisation.id)
                    .map(|node| TopologyNode {
                        id: node.id.clone(),
                        health: node.health,
                        times: node.times,
                        last_answer: node.last_answer.clone(),
                    })
                    .collect();
                nodes.sort_by(|a, b| a.id.cmp(&b.id));
                TopologyOrganisation {
                    id: organisation.id,
                    name: organisation.name,
                    health: organisation.health,
                    times: organisation.times,
                    nodes,
                }
            })
            .collect();
        Self {
            federation: description.federation.id.to_string(),
            callers,
            times,
            replica: members.replica,
            organisations,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Topology, TopologyCaller};
    use crate::federation::Health;
    use crate::views::overview::Part;
    use crate::views::trust::IssuerRole;
    use ferrofed_operator_api::nodes::NodeReport;
    use ferrofed_operator_api::query::QueryLog;
    use ferrofed_operator_api::trust::TrustReport;
    use openehr_federation::options::OptionsRoot;

    fn fixture<T: serde::de::DeserializeOwned>(name: &str) -> T {
        let path = format!(
            "{}/tests/fixtures/gateway/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        let text = std::fs::read_to_string(path).expect("the fixture reads");
        serde_json::from_str(&text).expect("the fixture parses")
    }

    #[test]
    fn every_organisation_holds_its_nodes_by_id() {
        let description: OptionsRoot = fixture("options.json");
        let report: NodeReport = fixture("nodes.json");
        let topology = Topology::of(&description, report, Part::Read { value: Vec::new() }, None);
        assert_eq!("example-federation", topology.federation);
        assert_eq!("replica-1", topology.replica);
        let ids: Vec<&str> = topology
            .organisations
            .iter()
            .map(|organisation| organisation.id.as_str())
            .collect();
        assert_eq!(vec!["org-a", "org-b"], ids);
        let b = &topology.organisations[1];
        let nodes: Vec<&str> = b.nodes.iter().map(|node| node.id.as_str()).collect();
        let mut sorted = nodes.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, nodes, "the nodes are listed by id");
        assert_eq!(
            Health::worst(b.nodes.iter().map(|node| node.health)),
            b.health
        );
    }

    #[test]
    fn every_issuer_on_the_trust_list_is_a_caller_with_its_queries_of_the_day() {
        let trust: TrustReport = fixture("trust.json");
        let log: QueryLog = fixture("queries.json");
        let callers = TopologyCaller::all(trust, Some(&log.summary));
        let read: Vec<(&str, IssuerRole, bool, Option<u64>)> = callers
            .iter()
            .map(|caller| {
                (
                    caller.iss.as_str(),
                    caller.role,
                    caller.contact_point,
                    caller.queries,
                )
            })
            .collect();
        assert_eq!(
            vec![
                (
                    "https://smart.example.org",
                    IssuerRole::Persons,
                    false,
                    Some(700)
                ),
                (
                    "https://smart.example.org/patients",
                    IssuerRole::Patients,
                    false,
                    Some(140)
                ),
                (
                    "https://ncp.example.net",
                    IssuerRole::Federation,
                    true,
                    Some(85)
                ),
                (
                    "https://idp.example.com",
                    IssuerRole::Persons,
                    false,
                    Some(0)
                ),
            ],
            read,
            "in the trust list's order, an issuer with no query counted as none"
        );
    }

    #[test]
    fn a_caller_has_no_count_when_the_query_record_is_unread() {
        let trust: TrustReport = fixture("trust.json");
        let callers = TopologyCaller::all(trust, None);
        assert!(callers.iter().all(|caller| caller.queries.is_none()));
    }
}
