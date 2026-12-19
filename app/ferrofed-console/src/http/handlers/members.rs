// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Federation pages: the organisations, one organisation, all nodes and
//! one node, and the probe of a node.
//!
//! Each page reads the self-description and the node report at once; a
//! failure of either is drawn as the page's failure, never as an empty list.
//! The probe runs on the gateway's admin listener as the operator and
//! returns to the node's page, which says what it showed in a toast.

use ferrofed_operator_api::nodes::NodeReport;
use ferrofed_registry::id::NodeId;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use openehr_federation::options::OptionsRoot;

use crate::gateway::{AccessToken, Failure, Gateway, GatewayError};
use crate::http::handlers::membership::{SAVED, Saved};
use crate::http::middleware::handle_inertia_requests::ACTION_FAILURE;
use crate::views::members::{Members, Probed};
use crate::views::operator::Signed;
use crate::views::overview::Part;
use crate::views::ownership::Ownership;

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
) -> (Result<Members, GatewayError>, Part<Ownership>) {
    let (members, resources) = tokio::join!(members(gateway, token), gateway.resources(token));
    (members, Part::of("resources", resources, Ownership::from))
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
    let (members, ownership) = owned(&gateway, &token).await;
    let members = Part::of("members", members, |members| members);
    inertia::render(
        "Organisations/Index",
        props! { members => members, ownership => ownership, saved => saved(&request) },
    )
}

/// One organisation with its nodes, `value: null` for one the federation
/// does not hold, with who owns it.
///
/// # Errors
/// Fails with `404` for a path that names no organisation.
pub async fn organisation(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Page> {
    let id = request.route("organisation").or_abort(404)?.to_owned();
    let (members, ownership) = owned(&gateway, &token).await;
    let organisation = Part::of("members", members, |members| members.organisation(&id));
    let action = request
        .session()
        .ok()
        .and_then(|session| session.pull::<Failure>(ACTION_FAILURE));
    Ok(inertia::render(
        "Organisations/Show",
        props! {
            id => id,
            organisation => organisation,
            ownership => ownership,
            saved => saved(&request),
            action => action,
        },
    ))
}

/// Every node, worst first.
pub async fn nodes(gateway: Inject<Gateway>, Signed(token): Signed) -> Page {
    let members = Part::of("members", members(&gateway, &token).await, |members| {
        members
    });
    inertia::render("Nodes/Index", props! { members => members })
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
    let (members, ownership) = owned(&gateway, &token).await;
    let node = Part::of("members", members, |members| members.node(id.as_str()));
    Ok(inertia::render(
        "Nodes/Show",
        props! {
            id => id.as_str(),
            node => node,
            ownership => ownership,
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
