// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! `GET /topology`: the federation as a graph.
//!
//! The self-description and the node report draw the gateway, the
//! organisations and their nodes; the trust list and the query record draw
//! the callers; the dependency report draws the services. Each part stands
//! alone, and a failure is drawn as the part's failure, never as an empty
//! graph.

use ferrofed_operator_api::health::DependencyReport;
use ferrofed_operator_api::nodes::NodeReport;
use ferrofed_operator_api::query::QueryListRequest;
use ferrofed_operator_api::trust::TrustReport;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use openehr_federation::options::OptionsRoot;

use crate::gateway::Gateway;
use crate::views::members::Times;
use crate::views::operator::Signed;
use crate::views::overview::Part;
use crate::views::services::Services;
use crate::views::topology::{Topology, TopologyCaller};

/// The Topology page.
pub async fn show(gateway: Inject<Gateway>, Signed(token): Signed) -> Page {
    // NOTE: no specification governs this: our own design; one record is the
    // least page the operator surface answers, and only its summary is read.
    let summary_only = QueryListRequest {
        limit: 1,
        ..QueryListRequest::default()
    };
    let (description, report, dependencies, trust, queries) = tokio::join!(
        gateway.report::<OptionsRoot>(&token),
        gateway.report::<NodeReport>(&token),
        gateway.report::<DependencyReport>(&token),
        gateway.report::<TrustReport>(&token),
        gateway.record(&token, &summary_only),
    );
    let summary = Part::of("query record", queries, |log| log.summary);
    let read = match &summary {
        Part::Read { value } => Some(value),
        Part::Failed { .. } => None,
    };
    let times = read.and_then(|summary| {
        summary
            .median_ms
            .zip(summary.p95_ms)
            .map(|(p50_ms, p95_ms)| Times { p50_ms, p95_ms })
    });
    let callers = Part::of("trust report", trust, |trust| {
        TopologyCaller::all(trust, read)
    });
    let topology = description.and_then(|description| {
        report.map(|report| Topology::of(&description, report, callers, times))
    });
    inertia::render(
        "Topology",
        props! {
            topology => Part::of("topology", topology, |topology| topology),
            services => Part::of("dependencies", dependencies, Services::from),
        },
    )
}
