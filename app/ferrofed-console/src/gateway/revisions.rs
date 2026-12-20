// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The configuration revisions on the gateway's admin listener.
//!
//! The reads: one page of the history, newest first
//! (`GET /admin/config/revisions`), one revision
//! (`GET /admin/config/revisions/{id}`), the keys that differ from one to
//! another (`GET /admin/config/revisions/{id}/diff/{other}`) and a revision
//! as TOML (`GET /admin/config/revisions/{id}/export`); the standing of the
//! running revision is `Gateway::admin_report::<Standing>`. The actions: the
//! apply, confirmation and approval of a revision, each a `POST` with no
//! body, the rollback of the running revision, and the import of a TOML
//! file as a revision that is not applied. No `POST` is retried. A revision
//! holds every secret as its file reference alone, so nothing read here
//! carries a secret value. No specification governs the console's use of
//! them: our own design.

use ferrofed_operator_api::operator::{Page, PageRequest};
use ferrofed_operator_api::revision::{Diff, Imported, Revision, RevisionId};
use http::{Method, StatusCode};
use openehr_its::rest::client::Request;

use crate::gateway::{AccessToken, Gateway, GatewayError};

/// The media type of a configuration file, as the import takes it.
const TOML: &str = "application/toml";

/// An action on one revision that names it in the path alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Applies the revision through the gateway's reload path.
    Apply,
    /// Confirms the running revision, which awaits its confirmation.
    Confirm,
    /// Approves the revision as an operator other than its author.
    Approve,
}

impl Action {
    /// The last segment of the action's path.
    const fn segment(self) -> &'static str {
        match self {
            Self::Apply => "apply",
            Self::Confirm => "confirm",
            Self::Approve => "approve",
        }
    }
}

/// The body of a rollback: the running revision the operator saw, and why.
#[derive(serde::Serialize)]
struct RollbackBody<'a> {
    current: RevisionId,
    reason: &'a str,
}

impl Gateway {
    /// Reads one page of the history, newest first.
    ///
    /// # Errors
    /// Returns [`GatewayError::NoAdmin`] when no admin listener is
    /// configured, [`GatewayError::Status`] for any answer but `200`, and
    /// [`GatewayError::Call`] when the call failed or the body is no page.
    pub async fn revisions(
        &self,
        token: &AccessToken,
        page: PageRequest,
    ) -> Result<Page<Revision>, GatewayError> {
        let mut request = Request::new(Method::GET, String::from("/admin/config/revisions"));
        request.query("offset", page.offset);
        request.query("limit", page.limit);
        self.admin_read(token, request).await
    }

    /// Reads the revision `id`.
    ///
    /// # Errors
    /// As [`Gateway::revisions`], a `404` (`revision-unknown`) among them.
    pub async fn revision(
        &self,
        token: &AccessToken,
        id: RevisionId,
    ) -> Result<Revision, GatewayError> {
        let path = format!("/admin/config/revisions/{id}");
        self.admin_read(token, Request::new(Method::GET, path))
            .await
    }

    /// Reads the keys that differ from revision `from` to revision `to`.
    ///
    /// # Errors
    /// As [`Gateway::revision`].
    pub async fn difference(
        &self,
        token: &AccessToken,
        (from, to): (RevisionId, RevisionId),
    ) -> Result<Diff, GatewayError> {
        let path = format!("/admin/config/revisions/{from}/diff/{to}");
        self.admin_read(token, Request::new(Method::GET, path))
            .await
    }

    /// Reads the revision `id` as the TOML text its export holds.
    ///
    /// # Errors
    /// As [`Gateway::revision`], and [`GatewayError::Unreported`] for a body
    /// that is not UTF-8 text.
    pub async fn export(
        &self,
        token: &AccessToken,
        id: RevisionId,
    ) -> Result<String, GatewayError> {
        let admin = self.admin.as_ref().ok_or(GatewayError::NoAdmin)?;
        let path = format!("/admin/config/revisions/{id}/export");
        let answer = self
            .answer(admin, Request::new(Method::GET, path), token)
            .await?;
        String::from_utf8(answer.into_body().to_vec()).map_err(|_text| GatewayError::Unreported {
            status: StatusCode::OK,
        })
    }

    /// Sends `action` on the revision `id`.
    ///
    /// # Errors
    /// Returns [`GatewayError::NoAdmin`] when no admin listener is
    /// configured, and [`GatewayError::Status`] for any answer but `200`:
    /// `409` (`approval-required`, `confirmation-pending`,
    /// `confirmation-unavailable`, `revision-stale`), `403`
    /// (`approval-own-revision`) and `422` (`configuration-invalid`) among
    /// them.
    pub async fn act(
        &self,
        token: &AccessToken,
        id: RevisionId,
        action: Action,
    ) -> Result<(), GatewayError> {
        let admin = self.admin.as_ref().ok_or(GatewayError::NoAdmin)?;
        let path = format!("/admin/config/revisions/{id}/{}", action.segment());
        self.answer(admin, Request::new(Method::POST, path), token)
            .await
            .map(drop)
    }

    /// Rolls the running revision `current` back to the one before it, for
    /// `reason`, which saves that content as a new revision and applies it.
    ///
    /// # Errors
    /// As [`Gateway::act`], `409` (`rollback-unavailable`) among them when
    /// no revision came before the running one.
    pub async fn roll_back(
        &self,
        token: &AccessToken,
        current: RevisionId,
        reason: &str,
    ) -> Result<(), GatewayError> {
        let admin = self.admin.as_ref().ok_or(GatewayError::NoAdmin)?;
        let mut request = Request::new(Method::POST, String::from("/admin/config/rollback"));
        request
            .json_body(&RollbackBody { current, reason }, None)
            .map_err(|source| GatewayError::Call { source })?;
        self.answer(admin, request, token).await.map(drop)
    }

    /// Saves `toml` as the revision after `base` for `reason`, not applied,
    /// and reads it with its changes against the running revision.
    ///
    /// # Errors
    /// As [`Gateway::act`], and for `400` (`body-invalid`), `409`
    /// (`resource-file-owned`, `revision-stale`) and `422`
    /// (`configuration-invalid`); [`GatewayError::Unreported`] for a `201`
    /// whose body is no import.
    pub async fn import(
        &self,
        token: &AccessToken,
        (base, reason): (Option<RevisionId>, &str),
        toml: &str,
    ) -> Result<Imported, GatewayError> {
        let admin = self.admin.as_ref().ok_or(GatewayError::NoAdmin)?;
        let mut request = Request::new(Method::POST, String::from("/admin/config/import"));
        if let Some(base) = base {
            request.query("base", base.get());
        }
        request.query("reason", reason);
        request
            .text_body(toml, TOML)
            .map_err(|source| GatewayError::Call { source })?;
        let (status, body) = self.exchange(admin, request, token).await?;
        if status != StatusCode::CREATED {
            return Err(GatewayError::Status { status, body });
        }
        // NOTE: no specification governs this: our own design; a 201 whose body is no
        // import cannot say which revision holds the file, so it is unreadable.
        serde_json::from_slice(body.raw()).map_err(|_unread| GatewayError::Unreported { status })
    }
}
