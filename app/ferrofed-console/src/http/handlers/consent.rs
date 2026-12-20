// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Consent page, `GET /consent`: the consent pre-filter's decisions of
//! the last day, newest first, and the settings that decide what callers
//! learn.
//!
//! The decisions are read from the gateway's operator surface, and the
//! settings from the running configuration and the resources report on its
//! admin listener; a failed read is drawn as that part's failure beside the
//! other. The address carries the filters alone, which name no patient
//! (§5.4.1, N33). No specification governs the console: our own design.

use ferrofed_operator_api::consent::{ConsentListRequest, ConsentOutcome};
use ferrofed_operator_api::console::Resources;
use ferrofed_operator_api::running::RunningConfig;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Serialize;

use crate::gateway::Gateway;
use crate::http::handlers::queries::given;
use crate::views::consent::{CallersLearn, Decisions};
use crate::views::operator::Signed;
use crate::views::overview::Part;

/// The rows a page of the decisions holds.
const PAGE: u64 = 25;

/// The decisions' filters, from the address.
#[laravel::query]
#[derive(Debug)]
pub struct ConsentQuery {
    /// One outcome: `refused`, `excluded` or `emergency`.
    pub outcome: Option<String>,
    /// Text the query id holds.
    pub search: Option<String>,
    /// One client.
    pub client: Option<String>,
    /// The page, from 1.
    #[default = 1]
    pub page: u64,
}

/// The filters the page draws back into its controls.
#[derive(Debug, Serialize)]
struct Filters {
    outcome: Option<ConsentOutcome>,
    search: Option<String>,
    client: Option<String>,
    page: u64,
}

/// `GET /consent`: one page of the decisions and the settings.
///
/// # Errors
/// Fails with `422` for an outcome that is none of the three.
pub async fn index(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Page> {
    let query: ConsentQuery = request.query().await?;
    let filters = Filters {
        outcome: match query.outcome.as_deref() {
            None | Some("") => None,
            Some(text) => Some(
                ConsentOutcome::ALL
                    .into_iter()
                    .find(|outcome| outcome.as_str() == text)
                    .or_abort(422)?,
            ),
        },
        search: given(query.search),
        client: given(query.client),
        page: query.page.max(1),
    };
    let asked = ConsentListRequest {
        offset: filters.page.saturating_sub(1).saturating_mul(PAGE),
        limit: PAGE,
        outcome: filters.outcome,
        search: filters.search.clone(),
        client: filters.client.clone(),
    };
    let (decisions, running, resources) = tokio::join!(
        gateway.record(&token, &asked),
        gateway.admin_report::<RunningConfig>(&token),
        gateway.admin_report::<Resources>(&token),
    );
    let decisions = Part::of("consent record", decisions, Decisions::from);
    let settings = Part::of(
        "running configuration",
        running.and_then(|running| resources.map(|resources| (running, resources))),
        CallersLearn::from,
    );
    Ok(inertia::render(
        "Consent/Index",
        props! { decisions => decisions, settings => settings, filters => filters },
    ))
}
