// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Self-description page, `GET /self-description`.
//!
//! It draws what a client reads at `OPTIONS {base}/` (§7a.2, N30) by
//! section, and offers the same document as a JSON download. The document
//! names the gateway, its budgets and its member endpoints, never a
//! patient. No specification governs the console: our own design.

use laravel::http::Download;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use openehr_federation::options::OptionsRoot;

use crate::gateway::Gateway;
use crate::views::operator::Signed;
use crate::views::overview::Part;

/// The self-description as the gateway answers it.
pub async fn show(gateway: Inject<Gateway>, Signed(token): Signed) -> Page {
    let answer = gateway.report::<OptionsRoot>(&token).await;
    let description = Part::of("self-description", answer, std::convert::identity);
    inertia::render(
        "SelfDescription/Show",
        props! { description => description },
    )
}

/// `GET /self-description/export`: the self-description as one JSON
/// download; a failed read returns to the page, which draws the failure.
///
/// # Panics
/// Never: the self-description is the wire type the gateway answered,
/// which always writes as JSON.
pub async fn export(gateway: Inject<Gateway>, Signed(token): Signed) -> Response {
    let root = match gateway.report::<OptionsRoot>(&token).await {
        Ok(root) => root,
        Err(error) => {
            let failure = error.failure();
            tracing::warn!(action = "export self-description", kind = ?failure.kind, status = ?failure.status, "a read of the gateway failed");
            return Redirect::to("/self-description").into_response();
        }
    };
    #[expect(
        clippy::expect_used,
        reason = "the self-description read as its wire type always writes as JSON"
    )]
    let body =
        serde_json::to_vec_pretty(&root).expect("the self-description should always write as JSON");
    Download::new("self-description.json", body).into_response()
}
