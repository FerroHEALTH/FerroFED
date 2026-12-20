// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Integrity page: the incidents the replica keeps, open and resolved,
//! with each kind's count, and the operator's clear of an incident.
//!
//! A failed read is drawn as the page's failure, never as an empty list.
//! The clear names the incident by its number and runs on the gateway's
//! admin listener with the operator's reason, then returns to the page,
//! which says what the replica forgot in a toast. No `ehr_id` reaches a
//! prop, a path or a form (§5.4.1, N33). No specification governs the
//! console: our own design.

use ferrofed_operator_api::operator::IncidentReport;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::gateway::{Failure, Gateway};
use crate::http::middleware::handle_inertia_requests::ACTION_FAILURE;
use crate::views::integrity::{Cleared, Integrity};
use crate::views::operator::Signed;
use crate::views::overview::Part;

/// The session key of what a clear forgot, which the page draws once.
const CLEARED: &str = "cleared";

/// The clear's form.
#[laravel::input]
#[derive(Debug, Clone)]
pub struct ClearForm {
    /// Why the operator clears it.
    pub reason: Option<String>,
}

/// `GET /integrity`: the incidents, with what a clear just forgot or how
/// it failed.
pub async fn index(gateway: Inject<Gateway>, Signed(token): Signed, request: Request) -> Page {
    let session = request.session().ok();
    let cleared = session
        .as_ref()
        .and_then(|session| session.pull::<Cleared>(CLEARED));
    let action = session.and_then(|session| session.pull::<Failure>(ACTION_FAILURE));
    let report = gateway.report::<IncidentReport>(&token).await;
    let integrity = Part::of("incidents", report, Integrity::from);
    inertia::render(
        "Integrity/Index",
        props! { integrity => integrity, cleared => cleared, action => action },
    )
}

/// `POST /integrity/{sequence}/clear`: clears the `ehr_id` the incident is
/// about on the replica that answers, and returns to the page.
///
/// # Errors
/// Fails with `404` for a path that is no incident number and `422` for a
/// form that gives no reason.
pub async fn clear(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Redirect> {
    let sequence = request
        .route("sequence")
        .and_then(|sequence| sequence.parse::<u64>().ok())
        .or_abort(404)?;
    let form: ClearForm = request.parse()?;
    let reason = form.reason.as_deref().map_or("", str::trim);
    laravel::abort_if(reason.is_empty(), 422)?;
    let back = Redirect::to("/integrity");
    Ok(
        match gateway.clear_incident(&token, sequence, reason).await {
            Ok(cleared) => back.with(CLEARED, Cleared::of(sequence, cleared)),
            Err(error) => {
                let failure = error.failure();
                tracing::warn!(action = "clear incident", kind = ?failure.kind, status = ?failure.status, "an action on the gateway failed");
                back.with(ACTION_FAILURE, failure)
            }
        },
    )
}
