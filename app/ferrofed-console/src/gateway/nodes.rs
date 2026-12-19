// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The probe of one node on the gateway's admin listener.
//!
//! It runs `POST /admin/nodes/{node_id}/probe` as the operator, who the
//! gateway records with it, and names a node of the registry and no patient. No
//! specification governs the probe: our own design.

use ferrofed_operator_api::nodes::ProbeReport;
use ferrofed_registry::id::NodeId;
use http::Method;
use openehr_its::rest::client::Request;

use crate::gateway::{AccessToken, Gateway, GatewayError};

impl Gateway {
    /// Asks every active endpoint of `node` for the `OPTIONS` of its service
    /// root through the gateway, which records what each showed.
    ///
    /// # Errors
    /// Returns [`GatewayError::NoAdmin`] when no admin listener is
    /// configured, [`GatewayError::Status`] for a refusal, a `404` among
    /// them for a node the registry does not hold, and
    /// [`GatewayError::Call`] when the call failed or the answer is no
    /// probe report.
    pub async fn probe(
        &self,
        token: &AccessToken,
        node: &NodeId,
    ) -> Result<ProbeReport, GatewayError> {
        let admin = self.admin.as_ref().ok_or(GatewayError::NoAdmin)?;
        let request = Request::new(
            Method::POST,
            format!("/admin/nodes/{}/probe", node.as_str()),
        );
        self.answer(admin, request, token)
            .await?
            .json()
            .map_err(|source| GatewayError::Call { source })
    }
}
