// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! Who owns each member, as the Federation pages draw it.
//!
//! Read from the gateway's `GET /admin/config/resources`: the registry file
//! or a care services directory provides a member and it is read-only in
//! the console, or the console does through a configuration revision. A
//! member the console added and no revision applied yet is listed here
//! before the node report shows it. Every id is a routing id of the
//! registry, never a patient identifier (§5.4.1, N33). No specification
//! governs the console's model: our own design.

use ferrofed_operator_api::console::{ConsoleState, MemberResource, Owner, Resources};
use ferrofed_operator_api::revision::RevisionId;
use ferrofed_registry::snapshot::EndpointStatus;
use serde::Serialize;

use crate::views::members::Membership;

/// One member and who owns it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnedNode {
    /// The node's `node_id`.
    pub node: String,
    /// The organisation that operates it.
    pub organisation: String,
    /// The organisation's display name, for a member the console holds.
    pub organisation_name: Option<String>,
    /// The node's `system_id`.
    pub system_id: String,
    /// Its CDR product and version, for a member the console holds.
    pub product: Option<String>,
    /// Who provides it.
    pub owner: Owner,
    /// Where a member the console holds stands against the running registry.
    pub state: Option<ConsoleState>,
    /// Whether the endpoints of a member the console holds are in service,
    /// all of them or a part.
    pub membership: Membership,
    /// Its endpoints, by `endpoint_id`.
    pub endpoints: Vec<String>,
}

/// Who owns each member, and the revision a change is saved on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ownership {
    /// The newest revision, which a change is saved on top of.
    pub head: Option<u64>,
    /// The revision the gateway runs.
    pub running: Option<u64>,
    /// Every member, by `node_id`.
    pub nodes: Vec<OwnedNode>,
}

impl From<Resources> for Ownership {
    fn from(resources: Resources) -> Self {
        Self {
            head: resources.head.map(RevisionId::get),
            running: resources.running.map(RevisionId::get),
            nodes: resources.members.into_iter().map(OwnedNode::from).collect(),
        }
    }
}

impl From<MemberResource> for OwnedNode {
    fn from(resource: MemberResource) -> Self {
        let held = resource.member.as_ref();
        Self {
            node: resource.node.as_str().to_owned(),
            organisation: resource.organisation.as_str().to_owned(),
            organisation_name: held.and_then(|member| member.organisation.name.clone()),
            system_id: resource.system_id.as_str().to_owned(),
            product: held.and_then(|member| {
                let named = [
                    member.node.product.as_deref(),
                    member.node.version.as_deref(),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" ");
                (!named.is_empty()).then_some(named)
            }),
            owner: resource.owner,
            state: resource.state,
            membership: Membership::of(
                held.iter()
                    .flat_map(|member| &member.endpoints)
                    .map(|endpoint| endpoint.status == EndpointStatus::Suspended),
            ),
            endpoints: resource
                .endpoints
                .iter()
                .map(|endpoint| endpoint.as_str().to_owned())
                .collect(),
        }
    }
}
