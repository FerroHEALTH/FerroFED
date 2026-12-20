// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The federation as the console draws it: the organisations, their nodes
//! and each node's endpoints, and the services the gateway asks.
//!
//! It is read from the gateway's self-description (`OPTIONS {base}/`,
//! §7a.2, N30), which lists every member endpoint with its managing
//! organisation (N20), its node and its membership status, and from the
//! last state the gateway observed of each endpoint and service
//! (`GET {base}/operator/dependencies`). Every id here is a routing id of the
//! registry, never a patient identifier (§5.4.1, N33). A state is sent as a
//! word the page translates. No specification governs the console's model:
//! our own design.

use std::collections::BTreeMap;

use ferrofed_operator_api::health::{DependencyReport, Indication, Observed};
use openehr_federation::options::{MemberEndpoint, OptionsRoot};
use serde::{Deserialize, Serialize};

/// The state of an endpoint, a node, an organisation or a service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Health {
    /// It answered the last request.
    Reachable,
    /// No request has reached it yet.
    NotProbed,
    /// It was reached and failed, or work waits for it.
    Degraded,
    /// It did not answer.
    Unreachable,
    /// Its membership is not active, so the gateway asks it nothing.
    Excluded,
}

impl Health {
    /// The state the gateway last observed, `None` for none observed.
    #[must_use]
    pub const fn of(observed: Option<Observed>) -> Self {
        match observed {
            Some(Observed::Up) => Self::Reachable,
            Some(Observed::Failing | Observed::Degraded) => Self::Degraded,
            Some(Observed::Down) => Self::Unreachable,
            Some(Observed::Unknown) | None => Self::NotProbed,
        }
    }

    /// Whether it asks for the operator's attention.
    #[must_use]
    pub const fn is_problem(self) -> bool {
        matches!(self, Self::Degraded | Self::Unreachable)
    }

    /// How bad it is, for the worst of several: a problem outranks a
    /// healthy state, and an excluded part counts least.
    pub(crate) const fn rank(self) -> u8 {
        match self {
            Self::Excluded => 0,
            Self::Reachable => 1,
            Self::NotProbed => 2,
            Self::Degraded => 3,
            Self::Unreachable => 4,
        }
    }

    /// The worst of `states`, `Excluded` for none.
    #[must_use]
    pub fn worst(states: impl IntoIterator<Item = Self>) -> Self {
        states
            .into_iter()
            .max_by_key(|state| state.rank())
            .unwrap_or(Self::Excluded)
    }
}

/// One member endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Endpoint {
    /// The `endpoint_id`.
    pub id: String,
    /// Its state.
    pub health: Health,
    /// The median latency over recent requests, in milliseconds.
    pub latency_ms_p50: Option<u64>,
    /// The 95th percentile latency over the same requests, in milliseconds.
    pub latency_ms_p95: Option<u64>,
}

/// One node and its endpoints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    /// The `node_id`, or the `endpoint_id` of an endpoint that names no node.
    pub id: String,
    /// The node's `system_id`, where known.
    pub system_id: Option<String>,
    /// Its state: the worst of its endpoints that take part.
    pub health: Health,
    /// Its endpoints, in the order the self-description lists them.
    pub endpoints: Vec<Endpoint>,
}

/// One organisation and its nodes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Organisation {
    /// The organisation's id.
    pub id: String,
    /// Its state: the worst of its nodes.
    pub health: Health,
    /// Its nodes, by id.
    pub nodes: Vec<Node>,
}

/// One service the gateway asks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Service {
    /// Its key in the dependency report, such as `resolver`, which the page
    /// names in words.
    pub key: String,
    /// Its state.
    pub health: Health,
    /// The class of the fault the gateway names beside it, such as
    /// `refused-credentials`, if any.
    pub fault: Option<String>,
}

/// The endpoint member in which the gateway names the 95th percentile
/// latency beside `latency_ms_p50`.
// NOTE: §7a.2 has a gateway name the statistic in the field; the gateway writes it in the open
// endpoint object of options-root.schema.json.
const LATENCY_MS_P95: &str = "latency_ms_p95";

/// The 95th percentile latency `endpoint` carries, or `None` where it names
/// none or names one that is no whole number of milliseconds.
fn p95(endpoint: &MemberEndpoint) -> Option<u64> {
    // NOTE: an unreadable statistic is shown as not measured; it is advisory and the page
    // never guesses one.
    endpoint
        .extra
        .get(LATENCY_MS_P95)
        .and_then(|raw| serde_json::from_str(raw.get()).ok())
}

/// The federation the console draws.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Federation {
    /// The organisations, by id.
    pub organisations: Vec<Organisation>,
    /// The services, by key.
    pub services: Vec<Service>,
    /// The replica whose observations the states are, as the dependency
    /// report names it.
    pub replica: Option<String>,
}

impl Federation {
    /// Builds the federation of `description` and `dependencies`.
    #[must_use]
    pub fn of(description: &OptionsRoot, dependencies: &DependencyReport) -> Self {
        let mut organisations: BTreeMap<String, BTreeMap<String, Node>> = BTreeMap::new();
        for endpoint in &description.endpoints {
            let id = endpoint.id.to_string();
            let health = if endpoint.status.as_str() == "active" {
                Health::of(dependencies.endpoints.get(&id).copied())
            } else {
                Health::Excluded
            };
            let node_id = endpoint.node_id.clone().unwrap_or_else(|| id.clone());
            let node = organisations
                .entry(endpoint.organisation.clone())
                .or_default()
                .entry(node_id.clone())
                .or_insert_with(|| Node {
                    id: node_id,
                    system_id: endpoint.system_id.clone(),
                    health: Health::Excluded,
                    endpoints: Vec::new(),
                });
            node.endpoints.push(Endpoint {
                id,
                health,
                latency_ms_p50: endpoint.latency_ms_p50,
                latency_ms_p95: p95(endpoint),
            });
            node.health = Health::worst(node.endpoints.iter().map(|endpoint| endpoint.health));
        }
        let organisations = organisations
            .into_iter()
            .map(|(id, nodes)| {
                let nodes: Vec<Node> = nodes.into_values().collect();
                Organisation {
                    id,
                    health: Health::worst(nodes.iter().map(|node| node.health)),
                    nodes,
                }
            })
            .collect();
        Self {
            organisations,
            services: services(dependencies),
            replica: dependencies.replica.clone(),
        }
    }

    /// Every node.
    pub fn nodes(&self) -> impl Iterator<Item = &Node> {
        self.organisations
            .iter()
            .flat_map(|organisation| organisation.nodes.iter())
    }
}

/// The services of `dependencies`, each with the fault its report names
/// beside it, by key.
#[must_use]
pub fn services(dependencies: &DependencyReport) -> Vec<Service> {
    let mut services: Vec<Service> = [
        ("resolver", dependencies.resolver),
        ("demographics", dependencies.demographics),
        ("localizer", dependencies.localizer),
        ("consent", dependencies.consent),
    ]
    .into_iter()
    .filter_map(|(key, observed)| {
        observed.map(|observed| Service {
            key: key.to_owned(),
            health: Health::of(Some(observed)),
            fault: None,
        })
    })
    .collect();
    for (key, indication) in &dependencies.bindings {
        if key.ends_with("_fault") {
            continue;
        }
        let (health, fault) = match indication {
            Indication::State(observed) => (Health::of(Some(*observed)), None),
            Indication::Fault(class) => (Health::Degraded, Some(class.clone())),
        };
        let fault = fault.or_else(
            || match dependencies.bindings.get(&format!("{key}_fault")) {
                Some(Indication::Fault(class)) => Some(class.clone()),
                _ => None,
            },
        );
        services.push(Service {
            key: key.clone(),
            health,
            fault,
        });
    }
    services.sort_by(|a, b| a.key.cmp(&b.key));
    services
}

#[cfg(test)]
mod tests {
    use super::Health;
    use ferrofed_operator_api::health::Observed;

    #[test]
    fn the_worst_state_wins_and_an_excluded_part_counts_least() {
        assert_eq!(
            Health::Degraded,
            Health::worst([Health::Reachable, Health::Degraded, Health::Excluded])
        );
        assert_eq!(
            Health::Unreachable,
            Health::worst([Health::Degraded, Health::Unreachable])
        );
        assert_eq!(Health::Excluded, Health::worst([Health::Excluded]));
        assert_eq!(Health::Excluded, Health::worst([]));
        assert_eq!(Health::NotProbed, Health::of(None));
        assert_eq!(Health::Degraded, Health::of(Some(Observed::Failing)));
    }
}
