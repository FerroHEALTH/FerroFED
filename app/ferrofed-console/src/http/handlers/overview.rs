// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! `GET /`: the Overview. Its reads run at once and each stands alone.

use ferrofed_operator_api::health::DependencyReport;
use ferrofed_operator_api::operator::{
    DeploymentReport, IncidentReport, PageRequest, StoredVersion,
};
use ferrofed_operator_api::query::QueryListRequest;
use ferrofed_operator_api::revision::Standing;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use openehr_federation::options::OptionsRoot;
use openehr_its::rest::generated::definition::StoredQuery;

use crate::federation::Federation;
use crate::gateway::Gateway;
use crate::views::operator::Signed;
use crate::views::overview::{Deployment, Incidents, Overview, Part};
use crate::views::queries::Figures;
use crate::views::revisions::Applied;

/// The recent queries the Overview lists.
const RECENT: u64 = 5;

/// The Overview page.
pub async fn show(gateway: Inject<Gateway>, Signed(token): Signed) -> Page {
    let recent = QueryListRequest {
        limit: RECENT,
        ..QueryListRequest::default()
    };
    let (description, dependencies, incidents, deployment, standing, stored, queries) = tokio::join!(
        gateway.report::<OptionsRoot>(&token),
        gateway.report::<DependencyReport>(&token),
        gateway.report::<IncidentReport>(&token),
        gateway.report::<DeploymentReport>(&token),
        gateway.admin_report::<Standing>(&token),
        gateway.page::<StoredVersion<StoredQuery>>(
            &token,
            PageRequest {
                offset: 0,
                limit: 1
            }
        ),
        gateway.record(&token, &recent),
    );
    let federation = description.and_then(|description| {
        dependencies.map(|dependencies| Federation::of(&description, &dependencies))
    });
    let overview = Overview {
        federation: Part::of("federation", federation, |federation| federation),
        incidents: Part::of("incidents", incidents, |report| Incidents::of(&report)),
        deployment: Part::of("deployment", deployment, Deployment::from),
        configuration: Part::of("revision standing", standing, |standing| {
            standing.current.as_ref().map(Applied::from)
        }),
        stored_queries: Part::of("stored queries", stored, |page| page.total),
        queries: Part::of("query record", queries, Figures::from),
    };
    inertia::render("Overview", props! { overview => overview })
}
