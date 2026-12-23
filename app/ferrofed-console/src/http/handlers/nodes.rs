// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! `/nodes/{node}/edit`: the form that changes a node the console holds, its
//! own fields and its endpoints.
//!
//! The form is drawn from the newest revision and saved on that revision, so
//! a change somebody else saved in between is refused by the gateway and
//! never written over. A node the registry file or a directory provides has
//! no form. No specification governs the console: our own design.

use ferrofed_operator_api::revision::{self, RevisionId};
use ferrofed_registry::id::NodeId;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::gateway::Gateway;
use crate::gateway::config::Change;
use crate::http::handlers::membership::{Changed, SAVED, Saved, held_of, logged};
use crate::http::handlers::secrets::text;
use crate::views::node_draft::{EndpointForm, NodeDraft, NodeFields, Problems, edited};
use crate::views::operator::Signed;
use crate::views::overview::Part;

/// The edit of a node.
#[laravel::input]
#[serde(rename_all = "camelCase")]
#[derive(Debug, Clone)]
pub struct NodeForm {
    /// The revision the form was drawn from, none before the first.
    pub base: Option<u64>,
    /// The node's openEHR `system_id`.
    pub system_id: Option<String>,
    /// Its CDR product, empty for none.
    pub product: Option<String>,
    /// Its CDR product version, empty for none.
    pub version: Option<String>,
    /// Its endpoints, every one it keeps and every new one.
    #[serde(default)]
    pub endpoints: Vec<EndpointForm>,
    /// Why it changes.
    pub reason: Option<String>,
}

/// The node the path names.
fn node_of(request: &Request) -> laravel::Result<NodeId> {
    // NOTE: a path that is no node id names nothing the registry could hold, so
    // it is not found.
    request
        .route("node")
        .and_then(|id| NodeId::new(id.to_owned()).ok())
        .or_abort(404)
}

/// `GET /nodes/{node}/edit`: the form, drawn from the newest revision.
///
/// # Errors
/// Fails with `404` for a node the console does not hold.
pub async fn edit(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Page> {
    let node = node_of(&request)?;
    let draft = match held_of(&gateway, &token, None, Some(node.as_str())).await {
        Ok(held) => {
            let (members, base) = held.or_abort(404)?;
            let member = members.first().or_abort(404)?;
            Part::Read {
                value: NodeDraft::of(member, base.map(RevisionId::get)),
            }
        }
        Err(error) => Part::Failed {
            failure: logged("edit node", &error),
        },
    };
    Ok(inertia::render(
        "Nodes/Edit",
        props! { id => node.as_str(), draft => draft },
    ))
}

/// `POST /nodes/{node}/edit`: saves the node as the form changes it.
///
/// It is saved as the revision after the one the form was drawn from, and
/// the answer returns to the node, or draws the form again with the fields
/// to correct or the gateway's refusal.
///
/// # Errors
/// Fails with `404` for a node the console does not hold and `422` for a
/// body that is not the form's.
pub async fn update(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Response> {
    let node = node_of(&request)?;
    let form: NodeForm = request.parse()?;
    let base = match form.base {
        None => None,
        Some(number) => Some(RevisionId::new(number).or_abort(422)?),
    };
    let member = match held_of(&gateway, &token, None, Some(node.as_str())).await {
        Ok(held) => held.or_abort(404)?.0.into_iter().next().or_abort(404)?,
        Err(error) => {
            let failure = logged("edit node", &error);
            return Ok(inertia::render(
                "Nodes/Edit",
                props! { id => node.as_str(), draft => Part::<NodeDraft>::Failed { failure } },
            )
            .into_response());
        }
    };
    let draft = Part::Read {
        value: NodeDraft::of(&member, form.base),
    };
    let fields = NodeFields {
        system_id: text(form.system_id.as_ref()),
        product: text(form.product.as_ref()),
        version: text(form.version.as_ref()),
    };
    let reason = revision::reason(form.reason.as_deref().unwrap_or_default());
    let checked = match (edited(&member, fields, &form.endpoints), reason) {
        (Ok(next), Some(reason)) => Ok((next, reason)),
        (next, reason) => {
            let mut problems = next.err().unwrap_or_default();
            if reason.is_none() {
                problems.insert(String::from("reason"), "reasonRequired");
            }
            Err(problems)
        }
    };
    let (next, reason) = match checked {
        Ok(checked) => checked,
        Err(problems) => return Ok(refused(&node, draft, problems)),
    };
    match gateway
        .save_member(&token, &next, Change { base, reason })
        .await
    {
        Ok(revision) => Ok(Redirect::to(format!("/nodes/{}", node.as_str()))
            .with(
                SAVED,
                Saved {
                    revision: revision.id.get(),
                    change: Changed::Edited,
                },
            )
            .into_response()),
        Err(error) => Ok(inertia::render(
            "Nodes/Edit",
            props! {
                id => node.as_str(),
                draft => draft,
                failure => logged("edit node", &error),
            },
        )
        .into_response()),
    }
}

/// The form drawn again with the fields to correct.
fn refused(node: &NodeId, draft: Part<NodeDraft>, problems: Problems) -> Response {
    inertia::render(
        "Nodes/Edit",
        props! { id => node.as_str(), draft => draft, problems => problems },
    )
    .into_response()
}
