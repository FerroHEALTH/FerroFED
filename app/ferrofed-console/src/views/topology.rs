// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The federation as the Topology page draws it: the gateway, each
//! organisation and its nodes with their state and answer times.
//!
//! It is the organisations and nodes of [`Members`] without the hourly
//! series the Federation pages chart, with the federation's id from the
//! self-description (`OPTIONS {base}/`, §7a.2, N30). The services the
//! gateway asks are read apart (`crate::views::services`). Every id is a
//! routing id of the registry, never a patient identifier (§5.4.1, N33). No
//! specification governs the console's model: our own design.

use ferrofed_operator_api::nodes::NodeReport;
use openehr_federation::options::OptionsRoot;
use serde::Serialize;

use crate::federation::Health;
use crate::views::members::{Answered, Members, Times};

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
    /// The replica whose observations the states are.
    pub replica: String,
    /// The organisations, by id.
    pub organisations: Vec<TopologyOrganisation>,
}

impl Topology {
    /// The topology of `report`, each node named as `description` names it.
    #[must_use]
    pub fn of(description: &OptionsRoot, report: NodeReport) -> Self {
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
            replica: members.replica,
            organisations,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Topology;
    use crate::federation::Health;
    use ferrofed_operator_api::nodes::NodeReport;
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
        let topology = Topology::of(&description, report);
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
}
