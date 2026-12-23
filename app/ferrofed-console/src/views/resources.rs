// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Resources and owners page's props: every member, onward credential,
//! binding section and stored-query version the gateway holds, with who
//! owns it and where one the console holds stands.
//!
//! Read from the gateway's `GET /admin/config/resources`. A resource the
//! configuration file or a care services directory provides is read-only in
//! the console. Every name is a routing id of the registry, an endpoint id,
//! a section's name or a stored query's name, never a patient identifier
//! (§5.4.1, N33). No specification governs these views: our own design.

use std::collections::BTreeMap;

use ferrofed_operator_api::console::{ConsoleState, Owner, Resources};
use ferrofed_operator_api::resource::Resource;
use ferrofed_operator_api::revision::RevisionId;
use serde::Serialize;

/// What a resource is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ResourceKind {
    /// A member: an organisation's node and its endpoints.
    Member,
    /// An endpoint's onward credentials.
    Credentials,
    /// A binding section.
    Binding,
    /// A stored-query version.
    StoredQuery,
}

/// One resource as the page lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceRow {
    /// What it is.
    pub kind: ResourceKind,
    /// Its name: `organisation / node`, an endpoint id, a section's
    /// configuration path or `name version`.
    pub name: String,
    /// The page that shows it, where the console has one.
    pub href: Option<String>,
    /// Who provides it.
    pub owner: Owner,
    /// Where one the console holds stands against the running revision.
    pub state: Option<ConsoleState>,
    /// Whether a change of it takes a second operator's approval.
    pub approval: bool,
}

/// Every resource, and the revisions they stand against.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceList {
    /// The revision the gateway runs.
    pub running: Option<u64>,
    /// The newest revision.
    pub head: Option<u64>,
    /// The resources, members first, then credentials, binding sections and
    /// stored queries.
    pub rows: Vec<ResourceRow>,
}

impl From<Resources> for ResourceList {
    fn from(resources: Resources) -> Self {
        let nodes: BTreeMap<String, String> = resources
            .members
            .iter()
            .flat_map(|member| {
                member.endpoints.iter().map(|endpoint| {
                    (
                        endpoint.as_str().to_owned(),
                        member.node.as_str().to_owned(),
                    )
                })
            })
            .collect();
        let members = resources.members.into_iter().map(|member| ResourceRow {
            kind: ResourceKind::Member,
            name: format!(
                "{} / {}",
                member.organisation.as_str(),
                member.node.as_str()
            ),
            href: Some(format!("/nodes/{}", member.node.as_str())),
            owner: member.owner,
            state: member.state,
            approval: false,
        });
        let approval = &resources.approval;
        let sections = resources.sections.into_iter().map(|section| {
            let (kind, name, href, needs) = match &section.resource {
                Resource::Credentials(endpoint) => {
                    let href = nodes.get(endpoint).map(|node| format!("/nodes/{node}"));
                    (ResourceKind::Credentials, endpoint.clone(), href, false)
                }
                Resource::Binding(binding) => (
                    ResourceKind::Binding,
                    binding.path().join("."),
                    Some(format!("/resources/bindings/{}", binding.as_str())),
                    approval.contains(binding),
                ),
                // NOTE: no specification governs this: our own design; a section the console does
                // not know yet is listed by its configuration path, never left out.
                other => (ResourceKind::Binding, other.path().join("."), None, false),
            };
            ResourceRow {
                kind,
                name,
                href,
                owner: section.owner,
                state: section.state,
                approval: needs,
            }
        });
        let queries = resources
            .stored_queries
            .into_iter()
            .map(|query| ResourceRow {
                kind: ResourceKind::StoredQuery,
                href: Some(format!("/stored-queries/{}", query.name)),
                name: format!("{} {}", query.name, query.version),
                owner: query.owner,
                state: None,
                approval: false,
            });
        let mut rows: Vec<ResourceRow> = members.chain(sections).chain(queries).collect();
        rows.sort_by_key(|row| row.kind);
        Self {
            running: resources.running.map(RevisionId::get),
            head: resources.head.map(RevisionId::get),
            rows,
        }
    }
}

#[cfg(test)]
mod tests {
    use ferrofed_operator_api::console::{ConsoleState, Owner, QueryResource, Resources};
    use ferrofed_operator_api::resource::{BindingSection, Resource, SectionResource};

    use super::{ResourceKind, ResourceList};

    fn section(resource: Resource, owner: Owner) -> SectionResource {
        SectionResource {
            resource,
            owner,
            state: (owner == Owner::Console).then_some(ConsoleState::Pending),
            settings: None,
            secrets: Vec::new(),
        }
    }

    #[test]
    fn every_resource_is_listed_with_its_owner_by_kind() {
        let resources = Resources {
            stored_queries: vec![QueryResource {
                name: "org.example::vital_signs".to_owned(),
                version: "1.2.0".to_owned(),
                owner: Owner::Store,
            }],
            sections: vec![
                section(Resource::Binding(BindingSection::Consent), Owner::Console),
                section(Resource::Credentials("node-b-pub".to_owned()), Owner::File),
            ],
            approval: vec![BindingSection::Consent],
            ..Resources::default()
        };
        let list = ResourceList::from(resources);
        let kinds: Vec<ResourceKind> = list.rows.iter().map(|row| row.kind).collect();
        assert_eq!(
            vec![
                ResourceKind::Credentials,
                ResourceKind::Binding,
                ResourceKind::StoredQuery
            ],
            kinds
        );
        let binding = &list.rows[1];
        assert!(binding.approval, "the consent section takes approval");
        assert_eq!(Some(ConsoleState::Pending), binding.state);
        assert_eq!("org.example::vital_signs 1.2.0", list.rows[2].name);
        assert_eq!(
            Some("/stored-queries/org.example::vital_signs"),
            list.rows[2].href.as_deref()
        );
    }
}
