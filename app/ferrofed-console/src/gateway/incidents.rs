// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The operator's clear of an integrity incident on the gateway's admin
//! listener.
//!
//! It runs `POST /admin/incidents/{sequence}/clear` as the operator, who the
//! gateway records with it and the reason, and names the incident by its
//! number, so no `ehr_id` passes through the console (§5.4.1, N33). No
//! specification governs the clear: our own design.

use ferrofed_operator_api::operator::{ClearRequest, ClearedEhrId};
use http::Method;
use openehr_its::rest::client::Request;

use crate::gateway::{AccessToken, Gateway, GatewayError};

impl Gateway {
    /// Clears the `ehr_id` the incident numbered `sequence` is about from the
    /// replica that answers, for `reason`.
    ///
    /// # Errors
    /// Returns [`GatewayError::NoAdmin`] when no admin listener is
    /// configured, [`GatewayError::Status`] for a refusal, a `404` among
    /// them for an incident the replica no longer keeps and a `400` for a
    /// reason it does not take, and [`GatewayError::Call`] when the call
    /// failed or the answer is no clear.
    pub async fn clear_incident(
        &self,
        token: &AccessToken,
        sequence: u64,
        reason: &str,
    ) -> Result<ClearedEhrId, GatewayError> {
        let call = |source| GatewayError::Call { source };
        let admin = self.admin.as_ref().ok_or(GatewayError::NoAdmin)?;
        let mut request = Request::new(Method::POST, format!("/admin/incidents/{sequence}/clear"));
        let body = ClearRequest {
            reason: reason.to_owned(),
        };
        request.json_body(&body, None).map_err(call)?;
        self.answer(admin, request, token)
            .await?
            .json()
            .map_err(call)
    }
}
