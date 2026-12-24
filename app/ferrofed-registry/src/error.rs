// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The registry's errors: an identifier that breaks its form, a bootstrap
//! document that refuses to load, a `creating_system_id` it cannot route, and
//! a sighting the learned map refuses.

use std::fmt;
use std::path::PathBuf;

use thiserror::Error;

use crate::error::document::DocumentFault;
use crate::id::{EndpointId, NodeId, OrganisationId, SystemId};

pub mod document;

/// The registry-owned namespace an [`IdError`] is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdKind {
    /// A `node_id`.
    Node,
    /// An `endpoint_id`.
    Endpoint,
    /// An organisation id.
    Organisation,
}

impl fmt::Display for IdKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Node => "node_id",
            Self::Endpoint => "endpoint_id",
            Self::Organisation => "organisation id",
        })
    }
}

/// An identifier that does not have the form its namespace requires.
#[derive(Debug, Clone, PartialEq, Error)]
#[non_exhaustive]
pub enum IdError {
    /// A registry-owned identifier was empty.
    #[error("an empty {kind}")]
    Empty {
        /// The namespace.
        kind: IdKind,
    },
    /// A registry-owned identifier was longer than
    /// [`MAX_ID_LEN`](crate::id::MAX_ID_LEN) bytes.
    #[error("{kind} {found:?} is longer than 64 bytes")]
    TooLong {
        /// The namespace.
        kind: IdKind,
        /// The value as given.
        found: String,
    },
    /// A registry-owned identifier held a character outside ASCII letters,
    /// digits, `.`, `-` and `_`, or did not start with a letter or digit.
    #[error(
        "{kind} {found:?} must be ASCII letters, digits, '.', '-' and '_', starting with a letter or digit"
    )]
    Malformed {
        /// The namespace.
        kind: IdKind,
        /// The value as given.
        found: String,
    },
    /// A `system_id` that is not an openEHR `uid`.
    #[error("system_id {found:?} is not an openEHR uid")]
    SystemId {
        /// The value as given.
        found: String,
        /// The openEHR lexical refusal.
        #[source]
        source: openehr_base::v1_3::base_types::identification::lexical::IdError,
    },
    /// An `ehr_id` that is not an openEHR `HIER_OBJECT_ID`.
    #[error("ehr_id {found:?} is not an openEHR HIER_OBJECT_ID")]
    EhrId {
        /// The value as given.
        found: String,
        /// The openEHR lexical refusal.
        #[source]
        source: openehr_base::v1_3::base_types::identification::lexical::IdError,
    },
}

/// What refers to an organisation: a node that it operates, or an endpoint
/// that it manages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Referrer {
    /// The `organisation` of a node.
    Node(NodeId),
    /// The `managing_organisation` of an endpoint (N20).
    Endpoint(EndpointId),
}

impl fmt::Display for Referrer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Node(id) => write!(f, "node {id}"),
            Self::Endpoint(id) => write!(f, "endpoint {id}"),
        }
    }
}

/// Returns `url` as an error shows it: its scheme, host, port and path, with
/// no userinfo, query or fragment, any of which may carry a credential.
#[must_use]
pub fn shown_url(url: &url::Url) -> String {
    let port = url.port().map_or_default(|port| format!(":{port}"));
    let host = url.host_str().unwrap_or_default();
    format!("{}://{host}{port}{}", url.scheme(), url.path())
}

/// Why an endpoint's base URL was refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum UrlFault {
    /// The value is not a URL.
    #[error("not a URL")]
    Parse(#[source] url::ParseError),
    /// The scheme is neither `https` nor `http`.
    #[error("the scheme {0:?} is neither https nor http")]
    Scheme(String),
    /// The URL carries a user name or a password; outbound credentials are
    /// configured per endpoint as secrets, never in the URL.
    #[error("the URL carries credentials")]
    Credentials,
    /// The URL carries a query string or a fragment, which a base URL cannot.
    #[error("a base URL carries no query string or fragment")]
    NotABase,
}

/// A bootstrap document that refuses to load (§12b.1).
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum LoadError {
    /// The document could not be read.
    #[error("the registry document {path} could not be read")]
    Read {
        /// The path given.
        path: PathBuf,
        /// The I/O failure.
        #[source]
        source: std::io::Error,
    },
    /// The document is not TOML of the registry's shape: a syntax error, an
    /// unknown or missing field, a value of the wrong type, or an identifier
    /// that breaks its form.
    #[error("the registry document does not have the registry's shape")]
    Parse(#[source] DocumentFault),
    /// The document admits no node.
    #[error("the registry document admits no node")]
    NoNode,
    /// Two organisations share an id.
    #[error("organisation {0} is declared twice")]
    DuplicateOrganisation(OrganisationId),
    /// Two nodes share a `node_id`.
    #[error("node {0} is declared twice")]
    DuplicateNode(NodeId),
    /// Two endpoints share an `endpoint_id`.
    #[error("endpoint {0} is declared twice")]
    DuplicateEndpoint(EndpointId),
    /// Two nodes share a `system_id`, which must be unique across the
    /// federation (§12b.2).
    #[error("system_id {system_id} is claimed by node {first} and node {second}")]
    DuplicateSystemId {
        /// The shared `system_id`.
        system_id: SystemId,
        /// The node declared first.
        first: NodeId,
        /// The node declared second.
        second: NodeId,
    },
    /// Two nodes, or one node twice, carry the same identifier.
    #[error("the node identifier {system}|{value} is carried by node {first} and node {second}")]
    DuplicateNodeIdentifier {
        /// The identifier system.
        system: String,
        /// The identifier value.
        value: String,
        /// The node declared first.
        first: NodeId,
        /// The node declared second (the same node for a repeat).
        second: NodeId,
    },
    /// A node identifier with an empty `system` or `value`.
    #[error("node {0} carries an identifier with an empty system or value")]
    EmptyNodeIdentifier(NodeId),
    /// A node's `product` or `version` is present and empty: an empty value
    /// describes nothing, and §9.5 reports these only as the gateway knows
    /// them.
    #[error("node {node} declares an empty {member}")]
    EmptyNodeDescription {
        /// The node.
        node: NodeId,
        /// `product` or `version`.
        member: &'static str,
    },
    /// A node's `time_zone` is no IANA time zone.
    #[error("node {node} declares time_zone {name:?}, which is no IANA time zone")]
    TimeZone {
        /// The node.
        node: NodeId,
        /// The name declared.
        name: String,
    },
    /// A node or an endpoint names an organisation the document does not
    /// declare.
    #[error("{referrer} names organisation {organisation}, which is not declared")]
    UnknownOrganisation {
        /// What names the organisation.
        referrer: Referrer,
        /// The undeclared organisation.
        organisation: OrganisationId,
    },
    /// An endpoint names a node the document does not declare.
    #[error("endpoint {endpoint} names node {node}, which is not declared")]
    UnknownNode {
        /// The endpoint.
        endpoint: EndpointId,
        /// The undeclared node.
        node: NodeId,
    },
    /// An endpoint's base URL was refused.
    #[error("endpoint {endpoint} has an unusable base URL")]
    EndpointUrl {
        /// The endpoint.
        endpoint: EndpointId,
        /// Why the URL was refused.
        #[source]
        fault: UrlFault,
    },
    /// Two endpoints share a base URL, so they would be one interface under
    /// two ids.
    #[error("endpoint {first} and endpoint {second} share the base URL {url}")]
    DuplicateEndpointUrl {
        /// The shared base URL, as normalised and shown by [`shown_url`]:
        /// its scheme, host, port and path alone.
        url: String,
        /// The endpoint declared first.
        first: EndpointId,
        /// The endpoint declared second.
        second: EndpointId,
    },
    /// An endpoint lists an empty consent refusal code, which no node's
    /// `Error` could carry as a refusal (§11.1, N27).
    #[error("endpoint {0} lists an empty consent refusal code")]
    EmptyConsentRefusalCode(EndpointId),
    /// A node with no `openehr-rest-query` endpoint, which no query could
    /// reach (a node has 1..* endpoints, § The four identifiers, and a
    /// native endpoint is a second one).
    #[error("node {0} has no endpoint")]
    NodeWithoutEndpoint(NodeId),
    /// An organisation that manages no endpoint, which §8.1 rules out: "an
    /// Organization manages 1..* Endpoints". An `ORGANISATION` selector
    /// naming it would select nothing.
    #[error("organisation {0} manages no endpoint (§8.1)")]
    OrganisationWithoutEndpoint(OrganisationId),
    /// An endpoint sets a key its connection type does not take.
    #[error("endpoint {endpoint} sets {key}, which its connection type does not take")]
    MisplacedKey {
        /// The endpoint.
        endpoint: EndpointId,
        /// The key.
        key: &'static str,
    },
    /// An `hl7-fhir-rest` endpoint declares no identifier system for the
    /// member's `ehr_id`, so the gateway could locate the member there by
    /// nothing it may send (N33).
    #[error(
        "endpoint {0} is an hl7-fhir-rest endpoint, serving the exchange format natively, and declares no ehr_id_system to locate the member's ehr_id in"
    )]
    NativeWithoutIdentifierSystem(EndpointId),
    /// An `hl7-fhir-rest` endpoint declares no category or no profile, or
    /// an empty one.
    #[error(
        "endpoint {endpoint} is an hl7-fhir-rest endpoint, serving the exchange format natively, and declares no usable {key}"
    )]
    NativeWithout {
        /// The endpoint.
        endpoint: EndpointId,
        /// `categories` or `profiles`.
        key: &'static str,
    },
    /// Two native endpoints of one node serve one category, so the member
    /// would be in no single mode for it.
    #[error(
        "node {node} serves the category {category} natively at endpoint {first} and endpoint {second}"
    )]
    NativeCategoryTwice {
        /// The node.
        node: NodeId,
        /// The category's code.
        category: String,
        /// The endpoint declared first.
        first: EndpointId,
        /// The endpoint declared second.
        second: EndpointId,
    },
    /// A `[[creating_system]]` mapping names an endpoint the document does
    /// not declare.
    #[error(
        "creating_system {creating_system_id} names endpoint {endpoint}, which is not declared"
    )]
    UnknownCreatingSystemEndpoint {
        /// The mapped `creating_system_id`.
        creating_system_id: SystemId,
        /// The undeclared endpoint.
        endpoint: EndpointId,
    },
    /// One `creating_system_id` is mapped twice, so the follow-up routing
    /// table would hold two answers for it (N21, §12.2).
    #[error(
        "creating_system {creating_system_id} is mapped to endpoint {first} and endpoint {second}"
    )]
    DuplicateCreatingSystemId {
        /// The doubly mapped `creating_system_id`.
        creating_system_id: SystemId,
        /// The endpoint of the first mapping.
        first: EndpointId,
        /// The endpoint of the second mapping (the same endpoint for a
        /// repeat).
        second: EndpointId,
    },
    /// A `[[creating_system]]` mapping names a member's own `system_id`,
    /// which already maps to that member (§12.4, N23).
    #[error(
        "creating_system {creating_system_id} is the system_id of node {node}, which maps to it already"
    )]
    CreatingSystemIdOfNode {
        /// The mapped `creating_system_id`.
        creating_system_id: SystemId,
        /// The node whose `system_id` it is.
        node: NodeId,
    },
}

/// A `creating_system_id` the registry cannot route: no member, registered
/// mapping or usable learned mapping answers for it (N21, §12.3).
///
/// A miss is never answered with a default endpoint: the caller falls back in
/// the order §12.3 states.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum CreatingSystemMiss {
    /// No member, registered mapping or learned mapping names it.
    #[error("creating_system_id {0} is neither a member's system_id nor mapped")]
    Unknown(SystemId),
    /// It was learned at two nodes, or against a registered mapping, and the
    /// integrity incident withdrew it.
    #[error("creating_system_id {0} has conflicting learned mappings and is not routed on")]
    Conflicted(SystemId),
}

/// A sighting the learned map refuses to record.
#[derive(Debug, Clone, PartialEq, Error)]
#[non_exhaustive]
pub enum ObserveError {
    /// The endpoint the version was seen at is not in the snapshot.
    #[error("endpoint {0} is not in the registry snapshot")]
    UnknownEndpoint(EndpointId),
    /// The version's `creating_system_id` is not an openEHR `uid`.
    #[error("the version's creating_system_id is not usable")]
    CreatingSystemId(#[source] IdError),
}
