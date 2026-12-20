// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! `GET /topology`: the federation as a graph.
//!
//! The self-description and the node report draw the gateway, the
//! organisations and their nodes, and the dependency report draws the
//! services. Each of the two parts stands alone, and a failure is drawn as
//! the part's failure, never as an empty graph.

use ferrofed_operator_api::health::DependencyReport;
use ferrofed_operator_api::nodes::NodeReport;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use openehr_federation::options::OptionsRoot;

use crate::gateway::Gateway;
use crate::views::operator::Signed;
use crate::views::overview::Part;
use crate::views::services::Services;
use crate::views::topology::Topology;

/// The Topology page.
pub async fn show(gateway: Inject<Gateway>, Signed(token): Signed) -> Page {
    let (description, report, dependencies) = tokio::join!(
        gateway.report::<OptionsRoot>(&token),
        gateway.report::<NodeReport>(&token),
        gateway.report::<DependencyReport>(&token),
    );
    let topology =
        description.and_then(|description| report.map(|report| Topology::of(&description, report)));
    inertia::render(
        "Topology",
        props! {
            topology => Part::of("topology", topology, |topology| topology),
            services => Part::of("dependencies", dependencies, Services::from),
        },
    )
}
