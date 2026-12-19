// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! `GET /`: the Overview. Its reads run at once and each stands alone.

use ferrofed_operator_api::health::DependencyReport;
use ferrofed_operator_api::operator::{
    DeploymentReport, IncidentReport, PageRequest, StoredVersion,
};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use openehr_federation::options::OptionsRoot;
use openehr_its::rest::generated::definition::StoredQuery;

use crate::federation::Federation;
use crate::gateway::Gateway;
use crate::views::operator::Signed;
use crate::views::overview::{Deployment, Incidents, Overview, Part};

/// The Overview page.
pub async fn show(gateway: Inject<Gateway>, Signed(token): Signed) -> Page {
    let (description, dependencies, incidents, deployment, stored) = tokio::join!(
        gateway.report::<OptionsRoot>(&token),
        gateway.report::<DependencyReport>(&token),
        gateway.report::<IncidentReport>(&token),
        gateway.report::<DeploymentReport>(&token),
        gateway.page::<StoredVersion<StoredQuery>>(
            &token,
            PageRequest {
                offset: 0,
                limit: 1
            }
        ),
    );
    let federation = description.and_then(|description| {
        dependencies.map(|dependencies| Federation::of(&description, &dependencies))
    });
    let overview = Overview {
        federation: Part::of("federation", federation, |federation| federation),
        incidents: Part::of("incidents", incidents, |report| Incidents::of(&report)),
        deployment: Part::of("deployment", deployment, Deployment::from),
        stored_queries: Part::of("stored queries", stored, |page| page.total),
    };
    inertia::render("Overview", props! { overview => overview })
}
