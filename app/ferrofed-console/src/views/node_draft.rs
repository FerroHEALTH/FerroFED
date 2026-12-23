// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! A node the console holds as its edit form starts from it, and the
//! member the form makes of it.
//!
//! The form changes the member the newest revision holds: a field left as
//! it was drawn, an endpoint the form keeps and every key the form does not
//! draw, such as an endpoint's consent refusal codes, stay as they are. The
//! rules of an endpoint are the registry's: a node has a Query API endpoint,
//! and an `hl7-fhir-rest` endpoint names its categories, its profiles and
//! the identifier system of the `ehr_id`. No specification governs the
//! console's forms: our own design.

use std::collections::{BTreeMap, BTreeSet};

use ferrofed_operator_api::console::{ConsoleEndpoint, ConsoleMember};
use ferrofed_registry::id::{EndpointId, SystemId};
use ferrofed_registry::snapshot::{ConnectionType, EndpointStatus};
use serde::Serialize;

use crate::http::handlers::secrets::text;

/// One endpoint of the form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EndpointDraft {
    /// Its `endpoint_id`, which is its identity.
    pub id: String,
    /// Its base URL.
    pub url: String,
    /// Its connection type.
    pub connection_type: ConnectionType,
    /// Whether it is in service.
    pub in_service: bool,
    /// The categories it serves, for an `hl7-fhir-rest` endpoint.
    pub categories: Vec<String>,
    /// The profiles its documents follow, for an `hl7-fhir-rest` endpoint.
    pub profiles: Vec<String>,
    /// The identifier system it is told the `ehr_id` in, for an
    /// `hl7-fhir-rest` endpoint.
    pub ehr_id_system: Option<String>,
}

/// A node as its form starts from it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeDraft {
    /// The organisation that operates it, by name or id.
    pub organisation: String,
    /// Its openEHR `system_id`.
    pub system_id: String,
    /// Its CDR product.
    pub product: Option<String>,
    /// Its CDR product version.
    pub version: Option<String>,
    /// Its endpoints, in the revision's order.
    pub endpoints: Vec<EndpointDraft>,
    /// The revision the form is drawn from, which its save is based on.
    pub base: Option<u64>,
}

impl NodeDraft {
    /// The form of `member` as the revision `base` holds it.
    #[must_use]
    pub fn of(member: &ConsoleMember, base: Option<u64>) -> Self {
        Self {
            organisation: member
                .organisation
                .name
                .clone()
                .unwrap_or_else(|| member.organisation.id.as_str().to_owned()),
            system_id: member.node.system_id.as_str().to_owned(),
            product: member.node.product.clone(),
            version: member.node.version.clone(),
            endpoints: member
                .endpoints
                .iter()
                .map(|endpoint| EndpointDraft {
                    id: endpoint.id.as_str().to_owned(),
                    url: endpoint.url.clone(),
                    connection_type: endpoint.connection_type,
                    in_service: endpoint.status == EndpointStatus::Active,
                    categories: endpoint.categories.clone(),
                    profiles: endpoint.profiles.clone(),
                    ehr_id_system: endpoint.ehr_id_system.clone(),
                })
                .collect(),
            base,
        }
    }
}

/// One endpoint as the form posts it.
#[laravel::input]
#[serde(rename_all = "camelCase")]
#[derive(Debug, Clone, Default)]
pub struct EndpointForm {
    /// The endpoint it changes, none for a new one.
    pub held: Option<String>,
    /// The id of a new one.
    pub id: Option<String>,
    /// Its base URL.
    pub url: Option<String>,
    /// The connection type of a new one.
    pub connection_type: Option<String>,
    /// Whether it is in service.
    #[serde(default)]
    pub in_service: bool,
    /// The categories it serves.
    #[serde(default)]
    pub categories: Vec<Option<String>>,
    /// The profiles its documents follow, none for a row left empty.
    #[serde(default)]
    pub profiles: Vec<Option<String>>,
    /// The identifier system it is told the `ehr_id` in.
    pub ehr_id_system: Option<String>,
}

/// The node's own fields as the form posts them.
#[derive(Debug, Clone, Copy)]
pub struct NodeFields<'a> {
    /// Its openEHR `system_id`.
    pub system_id: &'a str,
    /// Its CDR product, empty for none.
    pub product: &'a str,
    /// Its CDR product version, empty for none.
    pub version: &'a str,
}

/// The fields the form got wrong, each with the message key the page draws;
/// a field of an endpoint is named `endpoints.<position>.<field>`.
pub type Problems = BTreeMap<String, &'static str>;

/// `text`, `None` when it is empty.
fn given(text: &str) -> Option<String> {
    Some(text.trim())
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

/// The values of `texts` that hold anything, trimmed, each once and in
/// order.
fn listed(texts: &[Option<String>]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    texts
        .iter()
        .filter_map(|row| given(text(row.as_ref())))
        .filter(|text| seen.insert(text.clone()))
        .collect()
}

/// The connection type `word` names.
fn connection_type(word: &str) -> Option<ConnectionType> {
    match word {
        "openehr-rest-query" => Some(ConnectionType::OpenehrRestQuery),
        "hl7-fhir-rest" => Some(ConnectionType::Hl7FhirRest),
        _ => None,
    }
}

impl EndpointForm {
    /// The endpoint the row starts from: the one of `member` it names, or
    /// a new one of the id and the type it gives.
    fn start(
        &self,
        member: &ConsoleMember,
    ) -> Result<ConsoleEndpoint, (&'static str, &'static str)> {
        if let Some(held) = &self.held {
            return member
                .endpoints
                .iter()
                .find(|endpoint| endpoint.id.as_str() == held)
                .cloned()
                .ok_or(("id", "endpointGone"));
        }
        let id = EndpointId::new(text(self.id.as_ref()).to_owned())
            .map_err(|_refused| ("id", "idInvalid"))?;
        let connection_type = connection_type(text(self.connection_type.as_ref()))
            .ok_or(("connectionType", "connectionTypeInvalid"))?;
        Ok(ConsoleEndpoint {
            id,
            url: String::new(),
            connection_type,
            status: EndpointStatus::Active,
            consent_refusal_codes: Vec::new(),
            categories: Vec::new(),
            profiles: Vec::new(),
            ehr_id_system: None,
        })
    }

    /// The endpoint the row makes, or the fields it got wrong.
    fn endpoint(
        &self,
        member: &ConsoleMember,
    ) -> Result<ConsoleEndpoint, Vec<(&'static str, &'static str)>> {
        let mut endpoint = self.start(member).map_err(|problem| vec![problem])?;
        let mut problems = Vec::new();
        let url = text(self.url.as_ref());
        if url != endpoint.url {
            if crate::http::handlers::membership::is_base_url(url) {
                url.clone_into(&mut endpoint.url);
            } else {
                problems.push(("url", "urlInvalid"));
            }
        }
        endpoint.status = if self.in_service {
            EndpointStatus::Active
        } else {
            EndpointStatus::Suspended
        };
        if endpoint.connection_type == ConnectionType::Hl7FhirRest {
            endpoint.categories = listed(&self.categories);
            endpoint.profiles = listed(&self.profiles);
            endpoint.ehr_id_system = given(text(self.ehr_id_system.as_ref()));
            if endpoint.categories.is_empty() {
                problems.push(("categories", "categoriesRequired"));
            }
            if endpoint.profiles.is_empty() {
                problems.push(("profiles", "profilesRequired"));
            }
            if endpoint.ehr_id_system.is_none() {
                problems.push(("ehrIdSystem", "ehrIdSystemRequired"));
            }
        }
        if problems.is_empty() {
            Ok(endpoint)
        } else {
            Err(problems)
        }
    }
}

/// The member the form makes of `member`.
///
/// # Errors
/// Returns the fields it got wrong.
pub fn edited(
    member: &ConsoleMember,
    node: NodeFields<'_>,
    rows: &[EndpointForm],
) -> Result<ConsoleMember, Problems> {
    let mut problems = Problems::new();
    let mut next = member.clone();
    match SystemId::new(node.system_id.trim()) {
        Ok(system_id) => next.node.system_id = system_id,
        Err(_refused) => {
            problems.insert(String::from("systemId"), "systemIdInvalid");
        }
    }
    next.node.product = given(node.product);
    next.node.version = given(node.version);
    next.endpoints.clear();
    let mut ids = BTreeSet::new();
    let mut served = BTreeSet::new();
    for (position, row) in rows.iter().enumerate() {
        let mut wrong = |field: &str, key| {
            problems.insert(format!("endpoints.{position}.{field}"), key);
        };
        match row.endpoint(member) {
            Ok(endpoint) => {
                if !ids.insert(endpoint.id.as_str().to_owned()) {
                    wrong("id", "endpointTwice");
                }
                // NOTE: no specification governs this: our own design; the registry
                // refuses one category served by two endpoints of a node.
                for category in &endpoint.categories {
                    if !served.insert(category.clone()) {
                        wrong("categories", "categoryTwice");
                    }
                }
                next.endpoints.push(endpoint);
            }
            Err(fields) => {
                for (field, key) in fields {
                    wrong(field, key);
                }
            }
        }
    }
    let queried = rows.iter().any(|row| match &row.held {
        Some(held) => member.endpoints.iter().any(|endpoint| {
            endpoint.id.as_str() == held
                && endpoint.connection_type == ConnectionType::OpenehrRestQuery
        }),
        None => {
            connection_type(text(row.connection_type.as_ref()))
                == Some(ConnectionType::OpenehrRestQuery)
        }
    });
    if !queried {
        problems.insert(String::from("endpoints"), "queryEndpointRequired");
    }
    if problems.is_empty() {
        Ok(next)
    } else {
        Err(problems)
    }
}

#[cfg(test)]
mod tests {
    use ferrofed_operator_api::console::ConsoleMember;

    use super::{EndpointForm, NodeDraft, NodeFields, Problems, edited};

    /// A member with a key on every field the form draws and one it does
    /// not, the consent refusal codes.
    fn held() -> ConsoleMember {
        toml::from_str(
            r#"
            organisation = { id = "org-b", name = "Example Clinic B" }
            node = { id = "node-b", system_id = "cdr-b.example.org", product = "FerroEHR", version = "0.9.0" }

            [[endpoints]]
            id = "node-b-pub"
            url = "https://cdr-b.example.org/openehr/v1"
            connection_type = "openehr-rest-query"
            status = "suspended"
            consent_refusal_codes = ["no-consent"]

            [[endpoints]]
            id = "node-b-fhir"
            url = "https://cdr-b.example.org/fhir"
            connection_type = "hl7-fhir-rest"
            status = "active"
            categories = ["Patient-Summaries", "nl-example"]
            profiles = ["https://example.org/fhir/StructureDefinition/one", "https://example.org/fhir/StructureDefinition/two"]
            ehr_id_system = "urn:oid:2.999.1"
            "#,
        )
        .expect("a member")
    }

    /// The rows the page posts for `draft`, nothing changed.
    fn untouched(draft: &NodeDraft) -> Vec<EndpointForm> {
        draft
            .endpoints
            .iter()
            .map(|endpoint| EndpointForm {
                held: Some(endpoint.id.clone()),
                id: Some(endpoint.id.clone()),
                url: Some(endpoint.url.clone()),
                connection_type: Some(endpoint.connection_type.code().to_owned()),
                in_service: endpoint.in_service,
                categories: endpoint.categories.iter().cloned().map(Some).collect(),
                profiles: endpoint.profiles.iter().cloned().map(Some).collect(),
                ehr_id_system: endpoint.ehr_id_system.clone(),
            })
            .collect()
    }

    const NODE: NodeFields<'static> = NodeFields {
        system_id: "cdr-b.example.org",
        product: "FerroEHR",
        version: "0.9.0",
    };

    fn row(id: &str, kind: &str) -> EndpointForm {
        EndpointForm {
            id: Some(id.to_owned()),
            url: Some(String::from("https://new.example.org/openehr/v1")),
            connection_type: Some(kind.to_owned()),
            in_service: true,
            ..EndpointForm::default()
        }
    }

    fn problems(rows: &[EndpointForm]) -> Problems {
        edited(&held(), NODE, rows).expect_err("the form is refused")
    }

    #[test]
    fn a_form_nobody_changed_makes_the_member_it_was_drawn_from() {
        let draft = NodeDraft::of(&held(), Some(4));
        assert_eq!(Ok(held()), edited(&held(), NODE, &untouched(&draft)));
    }

    #[test]
    fn a_changed_address_keeps_what_the_form_does_not_draw() {
        let mut rows = untouched(&NodeDraft::of(&held(), None));
        rows[0].url = Some(String::from("https://moved.example.org/openehr/v1"));
        let mut expected = held();
        expected.endpoints[0].url = String::from("https://moved.example.org/openehr/v1");
        assert_eq!(Ok(expected), edited(&held(), NODE, &rows));
    }

    #[test]
    fn an_added_and_a_removed_endpoint_leave_the_others_whole() {
        let mut rows = untouched(&NodeDraft::of(&held(), None));
        rows.remove(1);
        rows.push(row("node-b-new", "openehr-rest-query"));
        let next = edited(&held(), NODE, &rows).expect("a member");
        assert_eq!(held().endpoints[0], next.endpoints[0]);
        assert_eq!("node-b-new", next.endpoints[1].id.as_str());
        assert_eq!(2, next.endpoints.len());
    }

    #[test]
    fn a_fhir_endpoint_names_its_categories_profiles_and_identifier_system() {
        let mut rows = untouched(&NodeDraft::of(&held(), None));
        rows.push(row("node-b-fhir-2", "hl7-fhir-rest"));
        assert_eq!(
            Problems::from([
                (String::from("endpoints.2.categories"), "categoriesRequired"),
                (
                    String::from("endpoints.2.ehrIdSystem"),
                    "ehrIdSystemRequired"
                ),
                (String::from("endpoints.2.profiles"), "profilesRequired"),
            ]),
            problems(&rows)
        );
    }

    #[test]
    fn a_category_two_endpoints_serve_is_refused() {
        let mut rows = untouched(&NodeDraft::of(&held(), None));
        rows.push(EndpointForm {
            categories: vec![Some(String::from("nl-example"))],
            profiles: vec![Some(String::from("https://example.org/p")), None],
            ehr_id_system: Some(String::from("urn:oid:2.999.1")),
            ..row("node-b-fhir-2", "hl7-fhir-rest")
        });
        assert_eq!(
            Some(&"categoryTwice"),
            problems(&rows).get("endpoints.2.categories")
        );
    }

    #[test]
    fn a_node_keeps_a_query_api_endpoint() {
        let rows = untouched(&NodeDraft::of(&held(), None));
        assert_eq!(
            Some(&"queryEndpointRequired"),
            problems(&rows[1..]).get("endpoints")
        );
    }

    #[test]
    fn an_id_used_twice_and_an_endpoint_that_is_gone_are_refused() {
        let mut rows = untouched(&NodeDraft::of(&held(), None));
        rows.push(row("node-b-pub", "openehr-rest-query"));
        rows.push(EndpointForm {
            held: Some(String::from("node-b-gone")),
            ..row("node-b-gone", "openehr-rest-query")
        });
        let problems = problems(&rows);
        assert_eq!(Some(&"endpointTwice"), problems.get("endpoints.2.id"));
        assert_eq!(Some(&"endpointGone"), problems.get("endpoints.3.id"));
    }
}
