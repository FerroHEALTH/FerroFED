// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The members the operator console owns, on the gateway's admin listener.
//!
//! `Gateway::admin_report::<Resources>` reads who owns each member
//! (`GET /admin/config/resources`). A change saves a configuration revision
//! on the newest one, which the operator applies on the Revisions page: a
//! member in place (`PUT /admin/config/members/{node_id}`) or its removal
//! (`POST /admin/config/members/{node_id}/remove`), and an endpoint's onward
//! credentials in place (`PUT /admin/config/credentials/{endpoint_id}`) or
//! their removal (`POST /admin/config/credentials/{endpoint_id}/remove`), and
//! the deployment-wide settings an operator changes
//! (`PUT /admin/config/settings`),
//! each answered `201` with the revision. A member or a section the
//! configuration file or a directory provides is refused `409`
//! (`resource-file-owned`). No `PUT` or `POST` is retried. A
//! member names registry ids and URLs, never a patient. No specification
//! governs the console's resources: our own design.

use ferrofed_operator_api::console::ConsoleMember;
use ferrofed_operator_api::resource::{BindingSection, SectionRequest};
use ferrofed_operator_api::revision::{Revision, RevisionId};
use ferrofed_registry::id::{EndpointId, NodeId};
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

/// The revision a change is saved on and why the operator makes it, the
/// body of a removal.
#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct Change<'a> {
    /// The newest revision, which the change is saved on top of.
    pub base: Option<RevisionId>,
    /// Why the operator makes it, kept in the revision.
    pub reason: &'a str,
}

impl Gateway {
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
        let path = format!(
            "/admin/config/members/{}",
            path_segment(&member.node.id.as_str())
        );
        let body = MemberSave {
            base: change.base,
            reason: change.reason,
            member,
        };
        self.saved(token, (Method::PUT, path), &body).await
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
        let path = format!(
            "/admin/config/members/{}/remove",
            path_segment(&node.as_str())
        );
        self.saved(token, (Method::POST, path), &change).await
    }

    /// Saves `section` as the onward credentials of `endpoint`, in place of
    /// the console's or beside the others, as the revision after
    /// `section.base`. A secret the section does not name keeps its
    /// reference.
    ///
    /// # Errors
    /// As [`Gateway::save_member`]; also `400` (`body-invalid`) for a
    /// secret the gateway cannot take, and `409`
    /// (`secret-store-unavailable`) for a value it has nowhere to write.
    pub async fn save_credentials(
        &self,
        token: &AccessToken,
        endpoint: &EndpointId,
        section: &SectionRequest,
    ) -> Result<Revision, GatewayError> {
        let path = format!(
            "/admin/config/credentials/{}",
            path_segment(&endpoint.as_str())
        );
        self.saved(token, (Method::PUT, path), section).await
    }

    /// Saves the revision after `change.base` without the console's onward
    /// credentials of `endpoint`.
    ///
    /// # Errors
    /// As [`Gateway::save_member`], a `404` (`resource-unknown`) among them
    /// for credentials the newest revision does not hold.
    pub async fn remove_credentials(
        &self,
        token: &AccessToken,
        endpoint: &EndpointId,
        change: Change<'_>,
    ) -> Result<Revision, GatewayError> {
        let path = format!(
            "/admin/config/credentials/{}/remove",
            path_segment(&endpoint.as_str())
        );
        self.saved(token, (Method::POST, path), &change).await
    }

    /// Saves `request` as the binding section `section`, in place of the
    /// console's or as a new one, as the revision after `request.base`. A
    /// secret the request does not name keeps its reference.
    ///
    /// # Errors
    /// As [`Gateway::save_credentials`]; also `404` (`resource-unknown`)
    /// for a section the gateway is built without.
    pub async fn save_binding(
        &self,
        token: &AccessToken,
        section: BindingSection,
        request: &SectionRequest,
    ) -> Result<Revision, GatewayError> {
        let path = format!("/admin/config/bindings/{}", section.as_str());
        self.saved(token, (Method::PUT, path), request).await
    }

    /// Saves the revision after `change.base` without the console's binding
    /// section `section`.
    ///
    /// # Errors
    /// As [`Gateway::remove_credentials`].
    pub async fn remove_binding(
        &self,
        token: &AccessToken,
        section: BindingSection,
        change: Change<'_>,
    ) -> Result<Revision, GatewayError> {
        let path = format!("/admin/config/bindings/{}/remove", section.as_str());
        self.saved(token, (Method::POST, path), &change).await
    }

    /// Sends `body` as a change to the admin listener at `path` and reads
    /// the revision its `201` carries.
    ///
    /// # Errors
    /// Returns [`GatewayError::NoAdmin`] when no admin listener is
    /// configured, and [`GatewayError::Status`] for any answer but `201`.
    pub async fn saved(
        &self,
        token: &AccessToken,
        (method, path): (Method, String),
        body: &impl serde::Serialize,
    ) -> Result<Revision, GatewayError> {
        let admin = self.admin.as_ref().ok_or(GatewayError::NoAdmin)?;
        let mut request = Request::new(method, path);
        request
            .json_body(body, None)
            .map_err(|source| GatewayError::Call { source })?;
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
