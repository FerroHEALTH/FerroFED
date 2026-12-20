// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Services pages: every service the gateway asks and one service,
//! each read from the dependency report. A failed read is drawn as the
//! page's failure, never as an empty list.

use ferrofed_operator_api::health::DependencyReport;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::gateway::Gateway;
use crate::views::operator::Signed;
use crate::views::overview::Part;
use crate::views::services::Services;

/// Every service.
pub async fn index(gateway: Inject<Gateway>, Signed(token): Signed) -> Page {
    let report = gateway.report::<DependencyReport>(&token).await;
    let services = Part::of("dependencies", report, Services::from);
    inertia::render("Services/Index", props! { services => services })
}

/// One service, `service: null` for a key the report does not name.
///
/// # Errors
/// Fails with `404` for a path that is no service key.
pub async fn show(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Page> {
    // NOTE: no specification governs this: our own design; a report key is lower case
    // letters and underscores, so any other path names no service.
    let key = request
        .route("service")
        .filter(|key| {
            key.starts_with(|c: char| c.is_ascii_lowercase())
                && key.chars().all(|c| c.is_ascii_lowercase() || c == '_')
        })
        .or_abort(404)?
        .to_owned();
    let report = gateway.report::<DependencyReport>(&token).await;
    let observed = Part::of("dependencies", report, |report| {
        Services::from(report).one(&key)
    });
    Ok(inertia::render(
        "Services/Show",
        props! { id => key, observed => observed },
    ))
}
