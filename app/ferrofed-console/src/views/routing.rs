// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The `creating_system_id` routes to an organisation's nodes, as its
//! Routing tab lists them.
//!
//! Read from `GET {base}/operator/creating-systems`, the routing table the
//! gateway follows a composition's `creating_system_id` by (§12.2, N21): a
//! member's own `system_id`, a mapping of the registry document, or one
//! learned from answers. A withdrawn mapping routes to no node and is not
//! listed. A `creating_system_id` names a system, never a patient (§5.4.1,
//! N33). No specification governs the console's model: our own design.

use std::collections::BTreeSet;

use ferrofed_operator_api::operator::{CreatingSystemEntry, RouteSource};
use serde::Serialize;

/// One route.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Route {
    /// The `creating_system_id`, as the registry or the answer spells it.
    pub creating_system_id: String,
    /// The node it routes to.
    pub node: String,
    /// The endpoint it routes through, where the route names one.
    pub endpoint: Option<String>,
    /// Where the route comes from.
    pub source: RouteSource,
}

/// The routes of `table` to one of `nodes`, in the table's order.
#[must_use]
pub fn routes_to(table: Vec<CreatingSystemEntry>, nodes: &BTreeSet<String>) -> Vec<Route> {
    table
        .into_iter()
        .filter_map(|entry| {
            let node = entry.node.filter(|node| nodes.contains(node))?;
            Some(Route {
                creating_system_id: entry.creating_system_id,
                node,
                endpoint: entry.endpoint,
                source: entry.source,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ferrofed_operator_api::operator::{CreatingSystemEntry, RouteSource};

    use super::routes_to;

    fn entry(id: &str, node: Option<&str>, source: RouteSource) -> CreatingSystemEntry {
        CreatingSystemEntry {
            creating_system_id: id.to_owned(),
            source,
            node: node.map(str::to_owned),
            endpoint: node.map(|node| format!("{node}-pub")),
        }
    }

    #[test]
    fn only_the_routes_to_the_nodes_are_listed() {
        let nodes = BTreeSet::from([String::from("node-b")]);
        let routes = routes_to(
            vec![
                entry("cdr-b.example.org", Some("node-b"), RouteSource::Member),
                entry("his-b.example.org", Some("node-b"), RouteSource::Learned),
                entry("cdr-a.example.org", Some("node-a"), RouteSource::Member),
                entry("old.example.org", None, RouteSource::Withdrawn),
            ],
            &nodes,
        );
        assert_eq!(2, routes.len());
        assert_eq!("his-b.example.org", routes[1].creating_system_id);
        assert_eq!(RouteSource::Learned, routes[1].source);
    }
}
