// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! `GET /help`: the book, what is new, the diagnostic and About.
//!
//! About states this build of the console (`crate::about`) and the
//! gateway's own product and version, read from its deployment report; a
//! read that fails is drawn as its failure beside the build.

use ferrofed_operator_api::operator::DeploymentReport;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::about::BUILD;
use crate::gateway::Gateway;
use crate::views::operator::Signed;
use crate::views::overview::{Deployment, Part};

/// The help page.
pub async fn show(gateway: Inject<Gateway>, Signed(token): Signed) -> Page {
    let deployment = Part::of(
        "deployment",
        gateway.report::<DeploymentReport>(&token).await,
        Deployment::from,
    );
    inertia::render("Help", props! { build => BUILD, gateway => deployment })
}
