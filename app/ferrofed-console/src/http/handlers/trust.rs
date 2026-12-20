// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Certificates and trust page, `GET /trust`.
//!
//! It draws the gateway's trust material read from
//! `GET {base}/operator/trust`, read-only because the configuration file
//! sets all of it. A failed read is drawn as the page's failure, never as
//! empty lists. No specification governs the console: our own design.

use jiff::Timestamp;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use ferrofed_operator_api::trust::TrustReport;

use crate::gateway::Gateway;
use crate::views::operator::Signed;
use crate::views::overview::Part;
use crate::views::trust::Trust;

/// The trust report, drawn at the time of the read.
pub async fn index(gateway: Inject<Gateway>, Signed(token): Signed) -> Page {
    let report = gateway.report::<TrustReport>(&token).await;
    let trust = Part::of("trust report", report, |report| {
        Trust::of(report, &gateway.jwks(), Timestamp::now())
    });
    inertia::render("Trust/Index", props! { trust => trust })
}
