// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Stored queries pages' props: the registry by qualified name, one
//! stored query with its versions, each member's copy of one version, and
//! the outcome of a distribution.
//!
//! A stored definition names no patient, because the gateway refuses one
//! that does before it is held (§12.7, §5.4.1, N33), so its AQL is shown as
//! the gateway holds it. No specification governs these views: our own
//! design.

use std::collections::BTreeMap;

use ferrofed_operator_api::console::Owner;
use ferrofed_operator_api::operator::StoredVersion;
use openehr_federation::outcome::{ErrorDetail, Outcome};
use openehr_its::rest::generated::definition::StoredQuery;
use serde::Serialize;

use crate::gateway::stored::Reported;

/// A version as three numbers, so `1.10.0` sorts after `1.9.0`.
fn rank(version: &str) -> Vec<u64> {
    // NOTE: ITS-REST Definition API: the registry holds `major.minor.patch` only, so
    // every part reads, and a part that would not only orders, never shows.
    version
        .split('.')
        .map(|part| part.parse().unwrap_or(0))
        .collect()
}

/// One stored query as the registry lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryRow {
    /// Its qualified name.
    pub name: String,
    /// The namespace of its name, before the `::`.
    pub namespace: String,
    /// Its newest version.
    pub newest: String,
    /// How many versions the registry holds.
    pub versions: usize,
    /// Who holds it.
    pub owner: Owner,
    /// When its newest version was saved, as the registry wrote it.
    pub saved: String,
}

/// The registry by qualified name, the names in order.
#[must_use]
pub fn registry(held: Vec<StoredVersion<StoredQuery>>) -> Vec<RegistryRow> {
    let mut by_name: BTreeMap<String, Vec<StoredVersion<StoredQuery>>> = BTreeMap::new();
    for version in held {
        by_name
            .entry(version.definition.name.to_string())
            .or_default()
            .push(version);
    }
    by_name
        .into_iter()
        .filter_map(|(name, mut versions)| {
            versions.sort_by_key(|version| rank(&version.definition.version.to_string()));
            let count = versions.len();
            let newest = versions.pop()?;
            Some(RegistryRow {
                namespace: name.split("::").next().unwrap_or_default().to_owned(),
                name,
                newest: newest.definition.version.to_string(),
                versions: count,
                owner: newest.owner,
                saved: newest.definition.saved,
            })
        })
        .collect()
}

/// One version of a stored query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Held {
    /// The version.
    pub version: String,
    /// When it was saved, as the registry wrote it.
    pub saved: String,
    /// Its AQL.
    pub aql: String,
}

/// One stored query with every version, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
    /// Its qualified name.
    pub name: String,
    /// Who holds it.
    pub owner: Owner,
    /// Every version, newest first.
    pub versions: Vec<Held>,
}

impl Detail {
    /// The stored query `name` of the versions `held`, `None` when it holds
    /// none.
    #[must_use]
    pub fn of(name: &str, mut held: Vec<StoredVersion<StoredQuery>>) -> Option<Self> {
        held.sort_by_key(|version| {
            std::cmp::Reverse(rank(&version.definition.version.to_string()))
        });
        let owner = held.first()?.owner;
        Some(Self {
            name: name.to_owned(),
            owner,
            versions: held
                .into_iter()
                .map(|version| Held {
                    version: version.definition.version.to_string(),
                    saved: version.definition.saved,
                    aql: version.definition.q.clone(),
                })
                .collect(),
        })
    }
}

/// One member's copy of a version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Copy {
    /// The endpoint asked.
    pub endpoint: String,
    /// Its node.
    pub node: Option<String>,
    /// Its organisation.
    pub organisation: Option<String>,
    /// Its §11.1 status: `active` where it holds the registry's text.
    pub status: String,
    /// The code of a member that does not hold it: `definition-missing`,
    /// `definition-differs`, or the node's own.
    pub code: Option<String>,
    /// How long it took to answer, in milliseconds.
    pub latency_ms: Option<u64>,
}

/// Each member's copy of one version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Copies {
    /// The gateway's status, `200` when every member holds it.
    pub status: u16,
    /// What the registry did: `stored`, `held`, or none for a check.
    pub registry: Option<String>,
    /// Each member, in the order the gateway reported them.
    pub members: Vec<Copy>,
}

impl From<Reported> for Copies {
    fn from(reported: Reported) -> Self {
        Self {
            status: reported.status.as_u16(),
            registry: reported.registry,
            members: reported
                .federation
                .endpoints()
                .iter()
                .map(|outcome| Copy {
                    endpoint: outcome.id().as_str().to_owned(),
                    node: outcome.node_id().map(str::to_owned),
                    organisation: outcome.organisation().map(str::to_owned),
                    status: outcome.status().as_str().to_owned(),
                    code: code(outcome.outcome()),
                    latency_ms: outcome.outcome().latency_ms(),
                })
                .collect(),
        }
    }
}

/// The `code` member of a node error's structured `error`.
fn code(outcome: &Outcome) -> Option<String> {
    let Outcome::NodeError {
        error: ErrorDetail::Object(members),
        ..
    } = outcome
    else {
        return None;
    };
    // NOTE: §11.1: a node's own error document may carry no code, which is no failure.
    members
        .get("code")
        .and_then(|raw| serde_json::from_str::<String>(raw.get()).ok())
}
