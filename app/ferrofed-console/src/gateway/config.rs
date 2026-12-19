// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The members the operator console owns, on the gateway's admin listener.
//!
//! [`Gateway::resources`] reads who owns each member
//! (`GET /admin/config/resources`). A change saves a configuration revision
//! on the newest one, which the operator applies on the Settings page: a
//! member in place (`PUT /admin/config/members/{node_id}`) or its removal
//! (`POST /admin/config/members/{node_id}/remove`), each answered `201`
//! with the revision. A member the registry file or a directory provides is
//! refused `409` (`resource-file-owned`). No `PUT` or `POST` is retried. A
//! member names registry ids and URLs, never a patient. No specification
//! governs the console's resources: our own design.

use ferrofed_operator_api::console::{ConsoleMember, Resources};
use ferrofed_operator_api::revision::{Revision, RevisionId};
use ferrofed_registry::id::NodeId;
use http::{Method, StatusCode};
use openehr_its::rest::client::{ErrorBody, Request, path_segment};

use crate::gateway::{AccessToken, Gateway, GatewayError};

/// The body of a member's save.
#[derive(serde::Serialize)]
struct MemberSave<'a> {
    base: Option<RevisionId>,
    reason: &'a str,
    member: &'a ConsoleMember,
}

/// The body of a member's removal.
#[derive(serde::Serialize)]
struct MemberRemoval<'a> {
    base: Option<RevisionId>,
    reason: &'a str,
}

/// The revision a change is saved on and why the operator makes it.
#[derive(Debug, Clone, Copy)]
pub struct Change<'a> {
    /// The newest revision, which the change is saved on top of.
    pub base: Option<RevisionId>,
    /// Why the operator makes it, kept in the revision.
    pub reason: &'a str,
}

impl Gateway {
    /// Reads every member and who owns it, with the revision a change is
    /// saved on.
    ///
    /// # Errors
    /// Returns [`GatewayError::NoAdmin`] when no admin listener is
    /// configured, [`GatewayError::Status`] for any answer but `200`, and
    /// [`GatewayError::Call`] when the call failed or the body is no report.
    pub async fn resources(&self, token: &AccessToken) -> Result<Resources, GatewayError> {
        let admin = self.admin.as_ref().ok_or(GatewayError::NoAdmin)?;
        let request = Request::new(Method::GET, "/admin/config/resources".to_owned());
        self.answer(admin, request, token)
            .await?
            .json()
            .map_err(|source| GatewayError::Call { source })
    }

    /// Saves `member` in place of the console's member of its `node_id`, or
    /// beside the others, as the revision after `change.base`.
    ///
    /// # Errors
    /// Returns [`GatewayError::NoAdmin`] when no admin listener is
    /// configured, and [`GatewayError::Status`] for a refusal: `409`
    /// (`resource-file-owned`) for a member the file or a directory
    /// provides, `409` (`revision-stale`) when another change came first,
    /// `422` (`configuration-invalid`) for a member the registry refuses.
    pub async fn save_member(
        &self,
        token: &AccessToken,
        member: &ConsoleMember,
        change: Change<'_>,
    ) -> Result<Revision, GatewayError> {
        let mut request = Request::new(
            Method::PUT,
            format!(
                "/admin/config/members/{}",
                path_segment(&member.node.id.as_str())
            ),
        );
        let body = MemberSave {
            base: change.base,
            reason: change.reason,
            member,
        };
        request
            .json_body(&body, None)
            .map_err(|source| GatewayError::Call { source })?;
        self.saved(request, token).await
    }

    /// Saves the revision after `change.base` without the console's member
    /// `node`.
    ///
    /// # Errors
    /// As [`Gateway::save_member`], a `404` (`resource-unknown`) among them
    /// for a node the newest revision does not hold.
    pub async fn remove_member(
        &self,
        token: &AccessToken,
        node: &NodeId,
        change: Change<'_>,
    ) -> Result<Revision, GatewayError> {
        let mut request = Request::new(
            Method::POST,
            format!(
                "/admin/config/members/{}/remove",
                path_segment(&node.as_str())
            ),
        );
        let body = MemberRemoval {
            base: change.base,
            reason: change.reason,
        };
        request
            .json_body(&body, None)
            .map_err(|source| GatewayError::Call { source })?;
        self.saved(request, token).await
    }

    /// Sends a change to the admin listener and reads the revision its
    /// `201` carries.
    async fn saved(&self, request: Request, token: &AccessToken) -> Result<Revision, GatewayError> {
        let admin = self.admin.as_ref().ok_or(GatewayError::NoAdmin)?;
        let (status, body) = self.exchange(admin, request, token).await?;
        revision(status, body)
    }
}

/// The revision a save's answer carries, or the refusal it is.
fn revision(status: StatusCode, body: ErrorBody) -> Result<Revision, GatewayError> {
    if status != StatusCode::CREATED {
        return Err(GatewayError::Status { status, body });
    }
    // NOTE: no specification governs this: our own design; a 201 whose body is no
    // revision cannot say which revision holds the change, so it is unreadable.
    serde_json::from_slice(body.raw()).map_err(|_unread| GatewayError::Unreported { status })
}
