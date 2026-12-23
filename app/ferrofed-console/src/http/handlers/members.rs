// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Federation pages: the organisations, one organisation, all nodes and
//! one node, and the probe of a node.
//!
//! Each page reads the self-description and the node report at once; a
//! failure of either is drawn as the page's failure, never as an empty list.
//! The probe runs on the gateway's admin listener as the operator and
//! returns to the node's page, which says what it showed in a toast.

use std::collections::BTreeSet;

use ferrofed_operator_api::console::{MemberResource, Resources};
use ferrofed_operator_api::nodes::NodeReport;
use ferrofed_operator_api::operator::CreatingSystemEntry;
use ferrofed_registry::id::{EndpointId, NodeId};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use openehr_federation::options::OptionsRoot;

use crate::gateway::{AccessToken, Failure, Gateway, GatewayError};
use crate::http::handlers::membership::{PARTLY, SAVED, Saved};
use crate::http::middleware::handle_inertia_requests::ACTION_FAILURE;
use crate::views::credentials::Credentials;
use crate::views::members::{Members, Probed};
use crate::views::operator::Signed;
use crate::views::overview::Part;
use crate::views::ownership::Ownership;
use crate::views::routing::routes_to;

/// The session key of what a probe showed, which the node's page draws once.
const PROBED: &str = "probed";

/// The organisations and nodes of the federation, read from the
/// self-description and the node report at once.
async fn members(gateway: &Gateway, token: &AccessToken) -> Result<Members, GatewayError> {
    let (description, report) = tokio::join!(
        gateway.report::<OptionsRoot>(token),
        gateway.report::<NodeReport>(token),
    );
    Ok(Members::of(&description?, report?))
}

/// The members with who owns each, read at once.
async fn owned(
    gateway: &Gateway,
    token: &AccessToken,
) -> (Result<Members, GatewayError>, Part<Resources>) {
    let (members, resources) = tokio::join!(
        members(gateway, token),
        gateway.admin_report::<Resources>(token)
    );
    (members, Part::of("resources", resources, |read| read))
}

/// Who owns each member, and the onward credentials of the endpoints of the
/// members `held` picks.
fn owned_with_credentials(
    resources: Part<Resources>,
    held: impl Fn(&MemberResource) -> bool,
) -> (Part<Ownership>, Part<Vec<Credentials>>) {
    let credentials = resources.view(|resources| {
        let endpoints: BTreeSet<&str> = resources
            .members
            .iter()
            .filter(|member| held(member))
            .flat_map(|member| member.endpoints.iter().map(EndpointId::as_str))
            .collect();
        resources
            .sections
            .iter()
            .filter_map(Credentials::of)
            .filter(|credentials| endpoints.contains(credentials.endpoint.as_str()))
            .collect()
    });
    (resources.map(Ownership::from), credentials)
}

/// What the change before this page saved, once.
fn saved(request: &Request) -> Option<Saved> {
    request
        .session()
        .ok()
        .and_then(|session| session.pull::<Saved>(SAVED))
}

/// The organisations.
pub async fn organisations(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> Page {
    let (members, resources) = owned(&gateway, &token).await;
    let members = Part::of("members", members, |members| members);
    inertia::render(
        "Organisations/Index",
        props! { members => members, ownership => resources.map(Ownership::from), saved => saved(&request) },
    )
}

/// One organisation with its nodes, `value: null` for one the federation
/// does not hold, with who owns it, its endpoints' onward credentials and
/// the `creating_system_id` routes to its nodes.
///
/// # Errors
/// Fails with `404` for a path that names no organisation.
pub async fn organisation(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Page> {
    let id = request.route("organisation").or_abort(404)?.to_owned();
    let ((members, resources), table) = tokio::join!(
        owned(&gateway, &token),
        gateway.every::<CreatingSystemEntry>(&token),
    );
    let organisation = Part::of("members", members, |members| members.organisation(&id));
    let mut nodes: BTreeSet<String> = BTreeSet::new();
    if let Part::Read {
        value: Some((_, rows)),
    } = &organisation
    {
        nodes.extend(rows.iter().map(|node| node.id.clone()));
    }
    if let Part::Read { value } = &resources {
        nodes.extend(
            value
                .members
                .iter()
                .filter(|member| member.organisation.as_str() == id)
                .map(|member| member.node.as_str().to_owned()),
        );
    }
    let routes = Part::of("creating systems", table, |table| routes_to(table, &nodes));
    let (ownership, credentials) =
        owned_with_credentials(resources, |member| member.organisation.as_str() == id);
    let session = request.session().ok();
    let partly = session
        .as_ref()
        .and_then(|session| session.pull::<Vec<String>>(PARTLY))
        .unwrap_or_default();
    let action = session.and_then(|session| session.pull::<Failure>(ACTION_FAILURE));
    Ok(inertia::render(
        "Organisations/Show",
        props! {
            id => id,
            organisation => organisation,
            ownership => ownership,
            credentials => credentials,
            routes => routes,
            saved => saved(&request),
            action => action,
            partly => partly,
        },
    ))
}

/// Every node, worst first, with who owns each, which says where a node may
/// be added.
pub async fn nodes(gateway: Inject<Gateway>, Signed(token): Signed) -> Page {
    let (members, resources) = owned(&gateway, &token).await;
    let members = Part::of("members", members, |members| members);
    inertia::render(
        "Nodes/Index",
        props! { members => members, ownership => resources.map(Ownership::from) },
    )
}

/// One node, `value: null` for one the federation does not hold, with what
/// a probe just showed or how it failed.
///
/// # Errors
/// Fails with `404` for a path that is no node id.
pub async fn node(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Page> {
    let id = node_id(&request)?;
    let session = request.session().ok();
    let probed = session
        .as_ref()
        .and_then(|session| session.pull::<Probed>(PROBED));
    let action = session.and_then(|session| session.pull::<Failure>(ACTION_FAILURE));
    let (members, resources) = owned(&gateway, &token).await;
    let node = Part::of("members", members, |members| members.node(id.as_str()));
    let (ownership, credentials) = owned_with_credentials(resources, |member| member.node == id);
    Ok(inertia::render(
        "Nodes/Show",
        props! {
            id => id.as_str(),
            node => node,
            ownership => ownership,
            credentials => credentials,
            probed => probed,
            action => action,
            saved => saved(&request),
        },
    ))
}

/// Probes the node and returns to its page.
///
/// # Errors
/// Fails with `404` for a path that is no node id.
pub async fn probe(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Redirect> {
    let id = node_id(&request)?;
    let back = Redirect::to(format!("/nodes/{}", id.as_str()));
    Ok(match gateway.probe(&token, &id).await {
        Ok(report) => back.with(PROBED, Probed::from(report)),
        Err(error) => {
            let failure = error.failure();
            tracing::warn!(action = "probe", kind = ?failure.kind, status = ?failure.status, "an action on the gateway failed");
            back.with(ACTION_FAILURE, failure)
        }
    })
}

/// The node the path names.
fn node_id(request: &Request) -> laravel::Result<NodeId> {
    // NOTE: a path that is no node id names nothing the registry could hold,
    // so it is not found.
    request
        .route("node")
        .and_then(|node| NodeId::try_from(node.to_owned()).ok())
        .or_abort(404)
}
