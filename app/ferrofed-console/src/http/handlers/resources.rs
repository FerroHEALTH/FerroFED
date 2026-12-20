// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Resources and owners page, `GET /resources`.
//!
//! Every member, onward credential, binding section and stored-query
//! version, with who owns it, read from the gateway's
//! `GET /admin/config/resources`. A failed read is drawn as the page's
//! failure. No specification governs the console: our own design.

use ferrofed_operator_api::console::Resources;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::gateway::Gateway;
use crate::views::operator::Signed;
use crate::views::overview::Part;
use crate::views::resources::ResourceList;

/// `GET /resources`: every resource and its owner.
pub async fn index(gateway: Inject<Gateway>, Signed(token): Signed) -> Page {
    let resources = Part::of(
        "resources",
        gateway.admin_report::<Resources>(&token).await,
        ResourceList::from,
    );
    inertia::render("Resources/Index", props! { resources => resources })
}
