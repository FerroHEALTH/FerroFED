// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The changes an operator makes to the members the console owns.
//!
//! An organisation is added with its first node and endpoint, a node is
//! added to one, an organisation is edited or removed, and a node is asked
//! or left out.
//!
//! Each change is a configuration revision on the newest one, saved through
//! the gateway's admin listener and applied on the Revisions page; an
//! organisation of several nodes is saved one node at a time, each on the
//! revision the one before made. A member the registry file or a directory
//! provides is never offered for a change, and the gateway refuses one
//! (`resource-file-owned`). No specification governs the console: our own
//! design.

use std::collections::BTreeMap;

use ferrofed_operator_api::console::{
    ConsoleEndpoint, ConsoleMember, ConsoleNode, ConsoleOrganisation, Owner, Resources,
};
use ferrofed_operator_api::revision::RevisionId;
use ferrofed_registry::id::{EndpointId, NodeId, OrganisationId, SystemId};
use ferrofed_registry::snapshot::{ConnectionType, EndpointStatus};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::{Deserialize, Serialize};

use crate::gateway::config::Change;
use crate::gateway::{AccessToken, Failure, Gateway, GatewayError};
use crate::http::middleware::handle_inertia_requests::ACTION_FAILURE;
use crate::views::operator::Signed;
use crate::views::overview::Part;
use crate::views::ownership::Ownership;

/// The session key of the revision a change saved, which the next page
/// says in a toast once.
pub const SAVED: &str = "saved";

/// The session flash that names the nodes a change saved before it failed.
pub const PARTLY: &str = "partly";

/// The revision a change saved, and what it did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    /// The newest revision the change saved.
    pub revision: u64,
    /// What the change did.
    pub change: Changed,
}

/// What a saved change did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Changed {
    /// It added an organisation or a node.
    Added,
    /// It edited an organisation or a node.
    Edited,
    /// It removed an organisation.
    Removed,
}

/// Who owns each member, read from the admin listener.
async fn ownership(gateway: &Gateway, token: &AccessToken) -> Part<Ownership> {
    Part::of(
        "resources",
        gateway.admin_report::<Resources>(token).await,
        Ownership::from,
    )
}

/// The form's starting point, from its address.
#[laravel::query]
#[derive(Debug)]
pub struct NewMember {
    /// The organisation a new node is for, none for a new organisation.
    pub organisation: Option<String>,
}

/// `GET /organisations/new`: the steps that add an organisation, or a node
/// to the organisation the address names.
///
/// # Errors
/// Fails with `422` for an address that is not the form's.
pub async fn create(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Page> {
    let asked: NewMember = request.query().await?;
    Ok(inertia::render(
        "Organisations/New",
        props! {
            ownership => ownership(&gateway, &token).await,
            organisation => asked.organisation.filter(|id| OrganisationId::new(id.clone()).is_ok()),
        },
    ))
}

/// The form that adds a member: an organisation, a node and its first
/// endpoint.
#[laravel::input]
#[serde(rename_all = "camelCase")]
#[derive(Clone)]
pub struct MemberForm {
    /// The organisation id.
    pub organisation: Option<String>,
    /// The organisation's display name.
    pub organisation_name: Option<String>,
    /// The node id.
    pub node: Option<String>,
    /// The node's openEHR `system_id`.
    pub system_id: Option<String>,
    /// The node's CDR product.
    pub product: Option<String>,
    /// The node's CDR product version.
    pub version: Option<String>,
    /// The endpoint id.
    pub endpoint: Option<String>,
    /// The endpoint's base URL.
    pub url: Option<String>,
    /// The endpoint's connection type.
    pub connection_type: Option<String>,
    /// The identifier system an `hl7-fhir-rest` endpoint is told the
    /// `ehr_id` in.
    pub ehr_id_system: Option<String>,
    /// Why the member is added.
    pub reason: Option<String>,
}

impl std::fmt::Debug for MemberForm {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // NOTE: no specification governs this: our own design; a URL may carry a
        // credential the gateway refuses, so the form shows only its ids.
        formatter
            .debug_struct("MemberForm")
            .field("organisation", &self.organisation)
            .field("node", &self.node)
            .field("endpoint", &self.endpoint)
            .finish_non_exhaustive()
    }
}

/// The trimmed text of `field`, empty for none.
fn text(field: Option<&String>) -> &str {
    field.map_or("", |value| value.trim())
}

/// The trimmed text of `field`, `None` when it is empty.
fn optional(field: Option<&String>) -> Option<String> {
    Some(text(field).to_owned()).filter(|value| !value.is_empty())
}

/// The problems of one form, each a field and the message key the page
/// draws.
type Problems = BTreeMap<&'static str, &'static str>;

impl MemberForm {
    /// The member the form asks to add and its reason, or the fields it got
    /// wrong.
    fn checked(&self) -> Result<(ConsoleMember, String), Problems> {
        let mut problems = Problems::new();
        let organisation = OrganisationId::new(text(self.organisation.as_ref()).to_owned())
            .map_err(|_refused| problems.insert("organisation", "idInvalid"))
            .ok();
        let node = NodeId::new(text(self.node.as_ref()).to_owned())
            .map_err(|_refused| problems.insert("node", "idInvalid"))
            .ok();
        let system_id = SystemId::new(text(self.system_id.as_ref()))
            .map_err(|_refused| problems.insert("systemId", "systemIdInvalid"))
            .ok();
        let endpoint = EndpointId::new(text(self.endpoint.as_ref()).to_owned())
            .map_err(|_refused| problems.insert("endpoint", "idInvalid"))
            .ok();
        let url = text(self.url.as_ref());
        if !is_base_url(url) {
            problems.insert("url", "urlInvalid");
        }
        let connection_type = match text(self.connection_type.as_ref()) {
            "openehr-rest-query" => Some(ConnectionType::OpenehrRestQuery),
            "hl7-fhir-rest" => Some(ConnectionType::Hl7FhirRest),
            _ => {
                problems.insert("connectionType", "connectionTypeInvalid");
                None
            }
        };
        let reason = text(self.reason.as_ref());
        if reason.is_empty() {
            problems.insert("reason", "reasonRequired");
        }
        let (
            Some(organisation),
            Some(node),
            Some(system_id),
            Some(endpoint),
            Some(connection_type),
            true,
        ) = (
            organisation,
            node,
            system_id,
            endpoint,
            connection_type,
            problems.is_empty(),
        )
        else {
            return Err(problems);
        };
        let fhir = connection_type == ConnectionType::Hl7FhirRest;
        let member = ConsoleMember {
            organisation: ConsoleOrganisation {
                id: organisation,
                name: optional(self.organisation_name.as_ref()),
            },
            node: ConsoleNode {
                id: node,
                system_id,
                product: optional(self.product.as_ref()),
                version: optional(self.version.as_ref()),
            },
            endpoints: vec![ConsoleEndpoint {
                id: endpoint,
                url: url.to_owned(),
                connection_type,
                status: EndpointStatus::Active,
                consent_refusal_codes: Vec::new(),
                categories: Vec::new(),
                profiles: Vec::new(),
                ehr_id_system: optional(self.ehr_id_system.as_ref()).filter(|_| fhir),
            }],
        };
        Ok((member, reason.to_owned()))
    }
}

/// Whether `text` is an absolute `http` or `https` URL with a host and no
/// user name or password, as the registry takes a base URL.
pub(crate) fn is_base_url(text: &str) -> bool {
    // NOTE: no specification governs this: our own design; text that is no URL is
    // the field's problem, which the page names, and nothing is sent.
    url::Url::parse(text).is_ok_and(|url| {
        matches!(url.scheme(), "http" | "https")
            && url.has_host()
            && url.username().is_empty()
            && url.password().is_none()
    })
}

/// The newest revision `ownership` names, which a change is saved on.
fn head(ownership: &Ownership) -> Option<RevisionId> {
    ownership.head.and_then(RevisionId::new)
}

/// Logs a failed change by its kind and status, never its body.
fn logged(action: &'static str, error: &GatewayError) -> Failure {
    let failure = error.failure();
    tracing::warn!(action, kind = ?failure.kind, status = ?failure.status, "an action on the gateway failed");
    failure
}

/// `POST /organisations/new`: saves the member the form names as a
/// revision and returns to the organisations, or draws the form again with
/// the fields to correct or the gateway's refusal.
///
/// # Errors
/// Fails with `422` for a body that is not the form's.
pub async fn store(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Response> {
    let form: MemberForm = request.parse()?;
    let asked = optional(request.query::<NewMember>().await?.organisation.as_ref());
    let held = gateway.admin_report::<Resources>(&token).await;
    let refused = |held: Part<Ownership>, problems: Option<Problems>, failure: Option<Failure>| {
        inertia::render(
            "Organisations/New",
            props! {
                ownership => held,
                organisation => asked.clone(),
                problems => problems,
                failure => failure,
            },
        )
        .into_response()
    };
    let resources = match held {
        Ok(resources) => Ownership::from(resources),
        Err(error) => {
            let failure = logged("add member", &error);
            return Ok(refused(Part::Failed { failure }, None, None));
        }
    };
    let checked = form.checked().and_then(|(member, reason)| {
        // The gateway puts a member in the place of the one with its node id,
        // so an id that is taken is a change of that node and never an add.
        if resources
            .nodes
            .iter()
            .any(|held| held.node == member.node.id.as_str())
        {
            return Err(Problems::from([("node", "nodeTaken")]));
        }
        Ok((member, reason))
    });
    let (member, reason) = match checked {
        Ok(checked) => checked,
        Err(problems) => {
            return Ok(refused(
                Part::Read { value: resources },
                Some(problems),
                None,
            ));
        }
    };
    let change = Change {
        base: head(&resources),
        reason: &reason,
    };
    match gateway.save_member(&token, &member, change).await {
        Ok(revision) => Ok(Redirect::to("/organisations")
            .with(
                SAVED,
                Saved {
                    revision: revision.id.get(),
                    change: Changed::Added,
                },
            )
            .into_response()),
        Err(error) => {
            let failure = logged("add member", &error);
            Ok(refused(
                Part::Read { value: resources },
                None,
                Some(failure),
            ))
        }
    }
}

/// The edit of an organisation the console owns.
#[laravel::input]
#[derive(Debug, Clone)]
pub struct OrganisationForm {
    /// Its display name, empty for none.
    pub name: Option<String>,
    /// Whether the gateway asks it: `active` or `suspended`.
    pub membership: Option<String>,
    /// Why it changes.
    pub reason: Option<String>,
}

/// What an edit does with the endpoints of an organisation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Endpoints {
    /// Each one stays as it is.
    Kept,
    /// Every one takes this status.
    Every(EndpointStatus),
}

impl Endpoints {
    /// What the word `membership` asks, `None` for a word that is none.
    fn asked(membership: &str) -> Option<Self> {
        match membership {
            "unchanged" => Some(Self::Kept),
            "active" => Some(Self::Every(EndpointStatus::Active)),
            "suspended" => Some(Self::Every(EndpointStatus::Suspended)),
            _ => None,
        }
    }
}

/// A change of several nodes that failed after it saved some of them.
#[derive(Debug)]
struct Stopped {
    /// The nodes whose revision was saved.
    saved: Vec<String>,
    /// What stopped it.
    error: Box<GatewayError>,
}

impl From<GatewayError> for Stopped {
    fn from(error: GatewayError) -> Self {
        Self {
            saved: Vec::new(),
            error: Box::new(error),
        }
    }
}

/// The members the console holds of the organisation `id`, and the
/// revision a change is saved on; `None` when it holds none.
async fn held_of(
    gateway: &Gateway,
    token: &AccessToken,
    organisation: Option<&str>,
    node: Option<&str>,
) -> Result<Option<(Vec<ConsoleMember>, Option<RevisionId>)>, GatewayError> {
    let resources = gateway.admin_report::<Resources>(token).await?;
    let members: Vec<ConsoleMember> = resources
        .members
        .into_iter()
        .filter(|held| held.owner == Owner::Console)
        .filter(|held| organisation.is_none_or(|id| held.organisation.as_str() == id))
        .filter(|held| node.is_none_or(|id| held.node.as_str() == id))
        .filter_map(|held| held.member)
        .collect();
    Ok((!members.is_empty()).then_some((members, resources.head)))
}

/// Saves each of `members` in turn, each on the revision the one before
/// made, and returns the last revision.
async fn save_each(
    gateway: &Gateway,
    token: &AccessToken,
    members: &[ConsoleMember],
    (base, reason): (Option<RevisionId>, &str),
) -> Result<Option<RevisionId>, Stopped> {
    let mut base = base;
    let mut saved = Vec::new();
    for member in members {
        match gateway
            .save_member(token, member, Change { base, reason })
            .await
        {
            Ok(revision) => base = Some(revision.id),
            Err(error) => {
                return Err(Stopped {
                    saved,
                    error: Box::new(error),
                });
            }
        }
        saved.push(member.node.id.as_str().to_owned());
    }
    Ok(base)
}

/// Where a change returns to, with what it saved or how it failed.
fn outcome(
    back: Redirect,
    action: &'static str,
    result: Result<Option<RevisionId>, Stopped>,
    change: Changed,
) -> Redirect {
    match result {
        Ok(Some(revision)) => back.with(
            SAVED,
            Saved {
                revision: revision.get(),
                change,
            },
        ),
        Ok(None) => back,
        Err(stopped) => back
            .with(ACTION_FAILURE, logged(action, &stopped.error))
            .with(PARTLY, stopped.saved),
    }
}

/// The organisation the path names.
fn organisation_of(request: &Request) -> laravel::Result<OrganisationId> {
    // NOTE: a path that is no organisation id names nothing the registry could
    // hold, so it is not found.
    request
        .route("organisation")
        .and_then(|id| OrganisationId::new(id.to_owned()).ok())
        .or_abort(404)
}

/// `PUT /organisations/{organisation}`: saves the organisation's name and
/// membership on every node the console holds of it, and returns to its
/// page.
///
/// A name that is still the one the form was drawn with and an
/// `unchanged` membership leave each node as it is.
///
/// # Errors
/// Fails with `404` for an organisation the console holds no node of, and
/// `422` for a form that does not read or names no reason.
pub async fn update(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Redirect> {
    let id = organisation_of(&request)?;
    let form: OrganisationForm = request.parse()?;
    let endpoints = Endpoints::asked(text(form.membership.as_ref())).or_abort(422)?;
    let reason = text(form.reason.as_ref());
    laravel::abort_if(reason.is_empty(), 422)?;
    let back = Redirect::to(format!("/organisations/{}", id.as_str()));
    let result = match held_of(&gateway, &token, Some(id.as_str()), None).await {
        Ok(None) => return Err(laravel::abort(404)),
        Ok(Some((mut members, base))) => {
            let name = optional(form.name.as_ref());
            let drawn = members
                .first()
                .and_then(|member| member.organisation.name.clone());
            for member in &mut members {
                if name != drawn {
                    member.organisation.name.clone_from(&name);
                }
                if let Endpoints::Every(status) = endpoints {
                    for endpoint in &mut member.endpoints {
                        endpoint.status = status;
                    }
                }
            }
            save_each(&gateway, &token, &members, (base, reason)).await
        }
        Err(error) => Err(Stopped::from(error)),
    };
    Ok(outcome(back, "edit organisation", result, Changed::Edited))
}

/// The removal of an organisation.
#[laravel::input]
#[derive(Debug, Clone)]
pub struct RemovalForm {
    /// The organisation id, typed to confirm.
    pub confirm: Option<String>,
    /// Why it leaves.
    pub reason: Option<String>,
}

/// `DELETE /organisations/{organisation}`: saves revisions without every
/// node the console holds of the organisation, and returns to the
/// organisations.
///
/// # Errors
/// Fails with `404` for an organisation the console holds no node of, and
/// `422` for a confirmation that is not its id or no reason.
pub async fn destroy(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Redirect> {
    let id = organisation_of(&request)?;
    let form: RemovalForm = request.parse()?;
    let reason = text(form.reason.as_ref());
    laravel::abort_if(
        text(form.confirm.as_ref()) != id.as_str() || reason.is_empty(),
        422,
    )?;
    let result = match held_of(&gateway, &token, Some(id.as_str()), None).await {
        Ok(None) => return Err(laravel::abort(404)),
        Ok(Some((members, base))) => {
            let mut base = base;
            let mut saved = Vec::new();
            let mut failed = None;
            for member in &members {
                match gateway
                    .remove_member(&token, &member.node.id, Change { base, reason })
                    .await
                {
                    Ok(revision) => {
                        base = Some(revision.id);
                        saved.push(member.node.id.as_str().to_owned());
                    }
                    Err(error) => {
                        failed = Some(error);
                        break;
                    }
                }
            }
            failed.map_or(Ok(base), |error| {
                Err(Stopped {
                    saved,
                    error: Box::new(error),
                })
            })
        }
        Err(error) => Err(Stopped::from(error)),
    };
    let back = match result {
        Ok(_) => Redirect::to("/organisations"),
        Err(_) => Redirect::to(format!("/organisations/{}", id.as_str())),
    };
    Ok(outcome(
        back,
        "remove organisation",
        result,
        Changed::Removed,
    ))
}

/// Whether the gateway asks one node.
#[laravel::input]
#[derive(Debug, Clone)]
pub struct AskedForm {
    /// Whether every endpoint of the node is in service.
    #[serde(default)]
    pub asked: bool,
    /// Why it changes.
    pub reason: Option<String>,
}

/// `PUT /nodes/{node}/membership`: puts every endpoint of a node the
/// console holds in or out of service, and returns to its page.
///
/// # Errors
/// Fails with `404` for a node the console does not hold, and `422` for a
/// form that names no reason.
pub async fn membership(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Redirect> {
    let node = request
        .route("node")
        .and_then(|id| NodeId::new(id.to_owned()).ok())
        .or_abort(404)?;
    let form: AskedForm = request.parse()?;
    let reason = text(form.reason.as_ref());
    laravel::abort_if(reason.is_empty(), 422)?;
    let status = if form.asked {
        EndpointStatus::Active
    } else {
        EndpointStatus::Suspended
    };
    let back = Redirect::to(format!("/nodes/{}", node.as_str()));
    let result = match held_of(&gateway, &token, None, Some(node.as_str())).await {
        Ok(None) => return Err(laravel::abort(404)),
        Ok(Some((mut members, base))) => {
            for member in &mut members {
                for endpoint in &mut member.endpoints {
                    endpoint.status = status;
                }
            }
            save_each(&gateway, &token, &members, (base, reason)).await
        }
        Err(error) => Err(Stopped::from(error)),
    };
    Ok(outcome(back, "node membership", result, Changed::Edited))
}

#[cfg(test)]
mod tests {
    use super::is_base_url;

    #[test]
    fn a_base_url_is_absolute_with_a_host_and_no_credential() {
        assert!(is_base_url("https://ehr.example.org/openehr/v1"));
        assert!(!is_base_url("ehr.example.org/openehr/v1"), "no scheme");
        assert!(!is_base_url("ftp://ehr.example.org/"), "no http");
        assert!(!is_base_url("https://user:secret@ehr.example.org/"));
    }
}
