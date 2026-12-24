// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The registry snapshot: the federation's members as the operator admitted
//! them (§12b.1), validated once and read unchanged by every query that took
//! it.

#![cfg_attr(
    feature = "schema",
    expect(
        clippy::disallowed_types,
        reason = "the `schema` feature's schemars derive expands to serde_json::Map"
    )
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::creating_system::CreatingSystemRoute;
use crate::document::Document;
use crate::error::LoadError;
use crate::error::document::DocumentFault;
use crate::id::{EndpointId, NodeId, OrganisationId, SystemId};
use crate::native::NativeEndpoint;

mod build;
pub mod join;

/// The connection type of an endpoint (N19, §15.2).
///
/// N19 requires a defined openEHR Query API code, and §15.2 forbids relying
/// on `hl7-fhir-rest` for an openEHR endpoint, so the one code a Query API
/// endpoint takes is `openehr-rest-query`, which FerroFED defines in the code
/// system [`ConnectionType::SYSTEM`] (N19, §15.2; the code system is our own
/// design, since no openEHR or HL7 code is registered). `hl7-fhir-rest`, the
/// HL7 `endpoint-connection-type` code, marks a member's own endpoint for
/// the exchange format ([`crate::native`]), never a Query API endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum ConnectionType {
    /// The openEHR ITS-REST Query API (`openehr-rest-query`).
    #[serde(rename = "openehr-rest-query")]
    OpenehrRestQuery,
    /// A FHIR REST interface (`hl7-fhir-rest`) serving a member's own
    /// exchange-format documents.
    #[serde(rename = "hl7-fhir-rest")]
    Hl7FhirRest,
}

impl ConnectionType {
    /// The code system `openehr-rest-query` belongs to, as a FHIR
    /// `Coding.system` names it.
    pub const SYSTEM: &str = "https://ferrofed.eu/fhir/CodeSystem/connection-type";

    /// The FHIR R4 `CodeSystem` of [`ConnectionType::SYSTEM`], as JSON: the
    /// complete list of the codes [`ConnectionType::from_code`] reads, which
    /// the documentation site serves at the system's URL.
    pub const DEFINITION: &str = include_str!("CodeSystem-connection-type.json");

    /// The connection type `code` names in [`ConnectionType::SYSTEM`], or
    /// `None` when the code system defines no such code.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "openehr-rest-query" => Some(Self::OpenehrRestQuery),
            _ => None,
        }
    }

    /// The code as the document and the directory write it.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::OpenehrRestQuery => "openehr-rest-query",
            Self::Hl7FhirRest => "hl7-fhir-rest",
        }
    }
}

/// Whether an endpoint is contacted.
///
/// A suspended endpoint is reported `excluded` with an operator-policy
/// reason and never contacted (§11.1); the rule for a suspended member is
/// FerroFED's own, because §12b.3 leaves revocation open.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum EndpointStatus {
    /// The endpoint is in service; the default when the document is silent.
    #[default]
    Active,
    /// The operator has taken the endpoint out of service.
    Suspended,
}

/// An organisation: one that operates a node, or the managing organisation of
/// an endpoint (N20).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Organisation {
    id: OrganisationId,
    name: Option<String>,
    identifiers: BTreeSet<OrganisationIdentifier>,
}

impl Organisation {
    /// The organisation's id.
    #[must_use]
    pub fn id(&self) -> &OrganisationId {
        &self.id
    }

    /// The organisation's display name, when the document gives one.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The organisation's identifiers as its directory publishes them,
    /// ordered and each once; empty for a registry in the native form.
    #[must_use]
    pub fn identifiers(&self) -> &BTreeSet<OrganisationIdentifier> {
        &self.identifiers
    }
}

/// An identifier a care services directory publishes for an organisation,
/// as `system|value` (mCSD `Organization.identifier`). It names an
/// organisation, never a patient.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct OrganisationIdentifier {
    system: String,
    value: String,
}

impl OrganisationIdentifier {
    /// The identifier system (a URI or an OID).
    #[must_use]
    pub fn system(&self) -> &str {
        &self.system
    }

    /// The identifier value within its system.
    #[must_use]
    pub fn value(&self) -> &str {
        &self.value
    }
}

/// An identifier by which a service outside the gateway (a localizer, a
/// directory) names a node, as `system|value`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct NodeIdentifier {
    system: String,
    value: String,
}

impl NodeIdentifier {
    /// The identifier system (a URI or an OID).
    #[must_use]
    pub fn system(&self) -> &str {
        &self.system
    }

    /// The identifier value within its system.
    #[must_use]
    pub fn value(&self) -> &str {
        &self.value
    }
}

/// A member of the federation: one organisation's CDR deployment, with its
/// openEHR `system_id` and its endpoints (§12b.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    id: NodeId,
    organisation: OrganisationId,
    system_id: SystemId,
    product: Option<String>,
    version: Option<String>,
    time_zone: Option<TimeZone>,
    identifiers: Vec<NodeIdentifier>,
}

impl Node {
    /// The node's `node_id`.
    #[must_use]
    pub fn id(&self) -> &NodeId {
        &self.id
    }

    /// The organisation that operates the node.
    #[must_use]
    pub fn organisation(&self) -> &OrganisationId {
        &self.organisation
    }

    /// The node's openEHR `system_id`, unique across the federation (§12b.2).
    #[must_use]
    pub fn system_id(&self) -> &SystemId {
        &self.system_id
    }

    /// The node's CDR product name, as the federation operator recorded it,
    /// or `None` when the registry does not say (§9.5, N40).
    #[must_use]
    pub fn product(&self) -> Option<&str> {
        self.product.as_deref()
    }

    /// The node's CDR product version, as the federation operator recorded
    /// it, or `None` when the registry does not say (§9.5, N40).
    #[must_use]
    pub fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }

    /// The time zone of the times the node writes without an offset, or `None`
    /// when the registry does not say, so nobody knows it.
    #[must_use]
    pub fn time_zone(&self) -> Option<&TimeZone> {
        self.time_zone.as_ref()
    }

    /// The identifiers outside services name the node by, in document order.
    #[must_use]
    pub fn identifiers(&self) -> &[NodeIdentifier] {
        &self.identifiers
    }
}

/// A reachable interface of a node: one base URL with one connection type
/// and exactly one managing organisation (N19, N20).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    id: EndpointId,
    node: NodeId,
    url: Url,
    connection_type: ConnectionType,
    managing_organisation: OrganisationId,
    status: EndpointStatus,
    consent_refusal_codes: BTreeSet<String>,
}

impl Endpoint {
    /// The endpoint's stable `endpoint_id` (N19).
    #[must_use]
    pub fn id(&self) -> &EndpointId {
        &self.id
    }

    /// The node the endpoint belongs to.
    #[must_use]
    pub fn node(&self) -> &NodeId {
        &self.node
    }

    /// The endpoint's ITS-REST base URL.
    #[must_use]
    pub fn url(&self) -> &Url {
        &self.url
    }

    /// The endpoint's connection type.
    #[must_use]
    pub fn connection_type(&self) -> ConnectionType {
        self.connection_type
    }

    /// The one organisation that manages the endpoint (N20).
    #[must_use]
    pub fn managing_organisation(&self) -> &OrganisationId {
        &self.managing_organisation
    }

    /// Whether the endpoint is in service.
    #[must_use]
    pub fn status(&self) -> EndpointStatus {
        self.status
    }

    /// The ITS-REST `Error` `code` values by which the endpoint's node marks a
    /// `403` as a consent refusal (§11.1, N27); empty when it marks none.
    #[must_use]
    pub fn consent_refusal_codes(&self) -> &BTreeSet<String> {
        &self.consent_refusal_codes
    }
}

/// The federation's membership as one immutable value.
///
/// Built from the reviewed bootstrap document, with every reference checked,
/// so a lookup either answers or the member does not exist. A query takes the
/// snapshot once and uses it to its end; a reload builds a new one. The
/// registry has no write API: admission is a reviewed change to the document
/// (§12b.1), or a member an operator saves and applies in the console, which
/// [`RegistrySnapshot::with_console`] joins to the document's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistrySnapshot {
    organisations: BTreeMap<OrganisationId, Organisation>,
    nodes: BTreeMap<NodeId, Node>,
    endpoints: BTreeMap<EndpointId, Endpoint>,
    natives: BTreeMap<EndpointId, NativeEndpoint>,
    by_system_id: BTreeMap<SystemId, NodeId>,
    creating_systems: BTreeMap<SystemId, EndpointId>,
    console: BTreeSet<NodeId>,
}

impl RegistrySnapshot {
    /// Reads and validates the bootstrap document at `path`.
    ///
    /// # Errors
    ///
    /// [`LoadError::Read`] when the file cannot be read, and every error of
    /// [`RegistrySnapshot::from_toml_str`].
    pub fn read(path: &Path) -> Result<Self, LoadError> {
        let text = std::fs::read_to_string(path).map_err(|source| LoadError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        Self::from_toml_str(&text)
    }

    /// Parses and validates a bootstrap document.
    ///
    /// # Errors
    ///
    /// [`LoadError::Parse`] when the text is not a document of the registry's
    /// shape, and the other [`LoadError`] variants when it is but its content
    /// breaks a membership rule: a duplicate id or `system_id`, a dangling
    /// reference, an unusable base URL, a node or an organisation with no
    /// endpoint, no node at all, or a `creating_system_id` mapped twice or
    /// mapped although it is a member's own `system_id`.
    pub fn from_toml_str(text: &str) -> Result<Self, LoadError> {
        let document: Document = toml::from_str(text)
            .map_err(|error| LoadError::Parse(DocumentFault::from_toml(&error, text)))?;
        let snapshot = Self::from_document(document)?;
        // NOTE: §8.1, "an Organization manages 1..* Endpoints", a native one too; a directory's
        // registry keeps one whose endpoints left it, and selecting it is a 404 (§11.2).
        let manages = |id: &OrganisationId| {
            snapshot.endpoints_managed_by(id).next().is_some()
                || snapshot
                    .native_endpoints()
                    .any(|n| n.managing_organisation() == id)
        };
        match snapshot.organisations.keys().find(|id| !manages(id)) {
            Some(organisation) => Err(LoadError::OrganisationWithoutEndpoint(organisation.clone())),
            None => Ok(snapshot),
        }
    }

    /// Validates a document another reader built, under the rules every form
    /// of the document meets.
    ///
    /// # Errors
    ///
    /// The [`LoadError`] variants other than [`LoadError::Read`],
    /// [`LoadError::Parse`] and [`LoadError::OrganisationWithoutEndpoint`]: a
    /// duplicate id or `system_id`, a dangling reference, an unusable base
    /// URL, a node with no endpoint, no node at all, or a `creating_system_id`
    /// mapped twice or mapped although it is a member's own `system_id`.
    pub fn from_document(document: Document) -> Result<Self, LoadError> {
        if document.nodes.is_empty() {
            return Err(LoadError::NoNode);
        }
        let organisations = build::organisations(document.organisations.into_iter().map(|o| {
            Organisation {
                id: o.id,
                name: o.name,
                identifiers: o
                    .identifiers
                    .into_iter()
                    .map(|identifier| OrganisationIdentifier {
                        system: identifier.system,
                        value: identifier.value,
                    })
                    .collect(),
            }
        }))?;
        let (nodes, by_system_id) = build::nodes(document.nodes, &organisations)?;
        let (endpoints, natives) = build::endpoints(document.endpoints, &nodes, &organisations)?;
        if let Some(node) = nodes
            .keys()
            .find(|node| !endpoints.values().any(|endpoint| endpoint.node == **node))
        {
            return Err(LoadError::NodeWithoutEndpoint(node.clone()));
        }
        let creating_systems =
            build::creating_systems(document.creating_systems, &endpoints, &by_system_id)?;
        Ok(Self {
            organisations,
            nodes,
            endpoints,
            natives,
            by_system_id,
            creating_systems,
            console: BTreeSet::new(),
        })
    }

    /// The organisation with this id.
    #[must_use]
    pub fn organisation(&self, id: &OrganisationId) -> Option<&Organisation> {
        self.organisations.get(id)
    }

    /// The node with this `node_id`.
    #[must_use]
    pub fn node(&self, id: &NodeId) -> Option<&Node> {
        self.nodes.get(id)
    }

    /// The endpoint with this `endpoint_id`.
    ///
    /// A native endpoint is never one, so no query reaches it and no
    /// directive names it (N19, §8).
    #[must_use]
    pub fn endpoint(&self, id: &EndpointId) -> Option<&Endpoint> {
        self.endpoints.get(id)
    }

    /// The native endpoint with this `endpoint_id`.
    #[must_use]
    pub fn native_endpoint(&self, id: &EndpointId) -> Option<&NativeEndpoint> {
        self.natives.get(id)
    }

    /// Every native endpoint, ordered by `endpoint_id`.
    pub fn native_endpoints(&self) -> impl Iterator<Item = &NativeEndpoint> {
        self.natives.values()
    }

    /// The native endpoint in service at which `node` serves the documents
    /// of the category `code` itself, or `None` when the member's data for
    /// it are mapped by the gateway.
    #[must_use]
    pub fn native_for(&self, node: &NodeId, code: &str) -> Option<&NativeEndpoint> {
        self.natives.values().find(|native| {
            native.node() == node
                && native.status() == EndpointStatus::Active
                && native.serves(code)
        })
    }

    /// The node whose openEHR `system_id` this is, compared as master05
    /// §"Composite Identifiers and Case" requires.
    #[must_use]
    pub fn node_for_system_id(&self, system_id: &SystemId) -> Option<&Node> {
        self.by_system_id
            .get(system_id)
            .and_then(|node| self.nodes.get(node))
    }

    /// The route the document gives a `creating_system_id`, or `None` when
    /// only a learned mapping could answer for it (N21, §12.2).
    ///
    /// A member's own `system_id` routes to that member, and a
    /// `[[creating_system]]` mapping routes to its endpoint, both compared as
    /// master05 §"Composite Identifiers and Case" requires.
    #[must_use]
    pub fn registered_route(&self, creating_system_id: &SystemId) -> Option<CreatingSystemRoute> {
        self.registered_creating_system(creating_system_id)
            .map(|(_, route)| route)
    }

    /// The route the document gives a `creating_system_id`, with the
    /// identifier as the document spells it, or `None` when only a learned
    /// mapping could answer for it (N21, §12.2).
    ///
    /// The spelling is the member's own `system_id` or the mapping's
    /// `creating_system_id`, which may differ in case from the one asked
    /// for, so a caller that names the system quotes the registry and never
    /// the request (§5.4.3).
    #[must_use]
    pub fn registered_creating_system(
        &self,
        creating_system_id: &SystemId,
    ) -> Option<(&SystemId, CreatingSystemRoute)> {
        if let Some((spelled, node)) = self.by_system_id.get_key_value(creating_system_id) {
            return Some((spelled, CreatingSystemRoute::Member { node: node.clone() }));
        }
        let (spelled, endpoint) = self.creating_systems.get_key_value(creating_system_id)?;
        self.endpoints.get(endpoint).map(|declared| {
            let route = CreatingSystemRoute::Registered {
                node: declared.node.clone(),
                endpoint: endpoint.clone(),
            };
            (spelled, route)
        })
    }

    /// Every `[[creating_system]]` mapping, ordered by `creating_system_id`.
    pub fn creating_systems(&self) -> impl Iterator<Item = (&SystemId, &EndpointId)> {
        self.creating_systems.iter()
    }

    /// Every organisation, ordered by id.
    pub fn organisations(&self) -> impl Iterator<Item = &Organisation> {
        self.organisations.values()
    }

    /// Whether the operator console provides the node, with its organisation
    /// and its endpoints, rather than the document.
    #[must_use]
    pub fn is_console(&self, node: &NodeId) -> bool {
        self.console.contains(node)
    }

    /// Every node, ordered by `node_id`.
    pub fn nodes(&self) -> impl Iterator<Item = &Node> {
        self.nodes.values()
    }

    /// Every endpoint, ordered by `endpoint_id`.
    pub fn endpoints(&self) -> impl Iterator<Item = &Endpoint> {
        self.endpoints.values()
    }

    /// The endpoints an organisation manages, ordered by `endpoint_id`: the
    /// endpoints an `ORGANISATION` selector stands for (§8.1, N20).
    pub fn endpoints_managed_by<'a>(
        &'a self,
        organisation: &'a OrganisationId,
    ) -> impl Iterator<Item = &'a Endpoint> {
        self.endpoints
            .values()
            .filter(move |endpoint| endpoint.managing_organisation == *organisation)
    }

    /// The endpoints of one node, ordered by `endpoint_id`.
    pub fn endpoints_of<'a>(&'a self, node: &'a NodeId) -> impl Iterator<Item = &'a Endpoint> {
        self.endpoints
            .values()
            .filter(move |endpoint| endpoint.node == *node)
    }

    /// The endpoint a member is asked through: its first active endpoint in
    /// `endpoint_id` order, or `None` when every one is suspended.
    ///
    /// A member is asked through one endpoint, because asking one node twice
    /// returns its rows twice. No specification governs the choice of that
    /// endpoint: our own design.
    #[must_use]
    pub fn asked_through(&self, node: &NodeId) -> Option<&Endpoint> {
        self.asked_through_among(node, |_| true)
    }

    /// The endpoint a member is asked through when a request lets only the
    /// endpoints `admits` accepts be asked: the first active one of those in
    /// `endpoint_id` order, or `None` when there is none.
    ///
    /// [`Self::asked_through`] is this rule over every endpoint.
    pub fn asked_through_among(
        &self,
        node: &NodeId,
        admits: impl Fn(&EndpointId) -> bool,
    ) -> Option<&Endpoint> {
        self.endpoints.values().find(|endpoint| {
            endpoint.node == *node
                && endpoint.status == EndpointStatus::Active
                && admits(&endpoint.id)
        })
    }
}
