// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! Each member node's answer times, which `GET {base}/operator/nodes`
//! reports, and the operator's probe of one node on the admin listener.
//!
//! The report reads what the replica already observed: each endpoint's
//! last state ([`crate::health::dependencies`]) and its answer times
//! ([`crate::metrics::latency`]). A node's own state is the worst its
//! active endpoints showed, and its percentiles are taken over the recent
//! requests of all its endpoints together. An organisation's are taken
//! over the recent requests of every endpoint of its nodes, because the
//! nodes' percentiles cannot be combined.
//!
//! The probe sends each active endpoint of one node the ITS-REST `OPTIONS`
//! of its service root under the gateway's own conveyance, within the
//! federation's per-node and overall budgets, and records what each showed
//! as every member request is recorded: its state, its answer time and the
//! node request metrics. It names no patient and no
//! EHR. The admin listener admits it for the operator scope and records it
//! with the operator who ran it. No specification governs the operator
//! surface or the probe: our own design.

use std::time::Instant;

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Response};
use ferrofed_engine::dispatch::Contact;
use ferrofed_engine::outbound_id::OutboundId;
use ferrofed_operator_api::health::Observed;
use ferrofed_operator_api::nodes::{
    EndpointTimes, LastAnswer, NodeReport, NodeTimes, OrganisationTimes, Percentiles, ProbeReport,
    ProbedEndpoint,
};
use ferrofed_registry::id::NodeId;
use ferrofed_registry::snapshot::{Endpoint, EndpointStatus};
use http::HeaderMap;
use jiff::Timestamp;
use std::collections::BTreeMap;
use std::sync::Arc;
use tracing::Instrument as _;

use crate::error::{self, Code};
use crate::facade::route::Deadlines;
use crate::facade::route::fan_out::{self, Asked};
use crate::federation::Federation;
use crate::health::dependencies::of_contact;
use crate::metrics::latency::Latencies;
use crate::request_id;
use crate::state::AppState;

/// The path of the operator's probe of one node by its registry id, on
/// the admin listener.
pub const PROBE: &str = "/admin/nodes/{node_id}/probe";

/// The message of a probe that carries a body.
const PROBE_TAKES_NO_BODY: &str =
    "the probe of a node takes no body: it names the node in the path alone";

/// Returns the report `GET {base}/operator/nodes` answers with at `now`.
///
/// It holds every organisation and every member node of the registry in id
/// order, each node with its endpoints; none when the gateway runs without
/// a registry.
#[must_use]
pub fn report(state: &AppState, now: Timestamp) -> NodeReport {
    let (organisations, nodes) = state.federation().map_or_else(
        || (Vec::new(), Vec::new()),
        |federation| {
            let observed = federation.dependencies().report().endpoints;
            let snapshot = federation.snapshot();
            let latencies = federation.latencies();
            let organisations = snapshot
                .organisations()
                .map(|organisation| OrganisationTimes {
                    organisation: organisation.id().as_str().to_owned(),
                    times: latencies
                        .of(snapshot
                            .nodes()
                            .filter(|node| node.organisation() == organisation.id())
                            .flat_map(|node| snapshot.endpoints_of(node.id()))
                            .map(Endpoint::id))
                        .map(percentiles),
                })
                .collect();
            let mut nodes: Vec<NodeTimes> = snapshot
                .nodes()
                .map(|node| {
                    let endpoints: Vec<&Endpoint> = snapshot.endpoints_of(node.id()).collect();
                    let named = snapshot
                        .organisation(node.organisation())
                        .and_then(|organisation| organisation.name());
                    timed(
                        (node.id().as_str(), node.organisation().as_str(), named),
                        &endpoints,
                        (&observed, latencies),
                        now,
                    )
                })
                .collect();
            nodes.sort_by(|a, b| a.node.cmp(&b.node));
            (organisations, nodes)
        },
    );
    NodeReport {
        replica: state.replica().to_string(),
        organisations,
        nodes,
    }
}

/// One node, `(node, organisation, named)` by id and the organisation's
/// display name, with its `endpoints` as the replica observed and timed them
/// up to `now`.
fn timed(
    (node, organisation, named): (&str, &str, Option<&str>),
    endpoints: &[&Endpoint],
    (observed, latencies): (&BTreeMap<String, Observed>, &Latencies),
    now: Timestamp,
) -> NodeTimes {
    let mut each: Vec<EndpointTimes> = endpoints
        .iter()
        .map(|endpoint| EndpointTimes {
            endpoint: endpoint.id().as_str().to_owned(),
            suspended: endpoint.status() == EndpointStatus::Suspended,
            state: observed
                .get(endpoint.id().as_str())
                .copied()
                .unwrap_or(Observed::Unknown),
            times: latencies.of([endpoint.id()]).map(percentiles),
            last_answer: latencies.last_answer(endpoint.id()),
            series: latencies.series(endpoint.id(), now),
        })
        .collect();
    each.sort_by(|a, b| a.endpoint.cmp(&b.endpoint));
    NodeTimes {
        node: node.to_owned(),
        organisation: organisation.to_owned(),
        organisation_name: named.map(str::to_owned),
        state: worst(each.iter().filter(|endpoint| !endpoint.suspended)),
        times: latencies
            .of(endpoints.iter().map(|endpoint| endpoint.id()))
            .map(percentiles),
        last_answer: each
            .iter()
            .filter_map(|endpoint| endpoint.last_answer)
            .max_by_key(|answer: &LastAnswer| answer.at),
        endpoints: each,
    }
}

/// The wire form of the replica's percentiles.
const fn percentiles(of: crate::metrics::latency::Percentiles) -> Percentiles {
    Percentiles {
        p50_ms: of.p50,
        p95_ms: of.p95,
    }
}

/// The worst state among `endpoints` that were observed, or
/// [`Observed::Unknown`] when none was.
// NOTE: no specification governs this: our own design; an endpoint nobody asked says
// nothing of the node, so it never hides what the node's other endpoints showed.
fn worst<'a>(endpoints: impl Iterator<Item = &'a EndpointTimes>) -> Observed {
    endpoints
        .map(|endpoint| endpoint.state)
        .filter(|state| *state != Observed::Unknown)
        .max_by_key(|state| severity(*state))
        .unwrap_or(Observed::Unknown)
}

/// How bad `state` is, for [`worst`].
const fn severity(state: Observed) -> u8 {
    match state {
        Observed::Unknown => 0,
        Observed::Up => 1,
        Observed::Degraded => 2,
        Observed::Failing => 3,
        Observed::Down => 4,
    }
}

/// `POST` [`PROBE`]: asks each active endpoint of the path's node for its
/// `OPTIONS`, records what each showed, and answers `200` with the
/// [`ProbeReport`].
///
/// The action takes no `body`. It is refused with `400` (`body-invalid`)
/// for a body, `404` (`not-found`) for a node the registry does not hold,
/// `404` (`no-destination`) for a node whose every endpoint is suspended
/// (§11.2), `501` when the gateway runs without a registry, and `500` when
/// the gateway cannot convey itself or cannot tell what became of a
/// request.
pub async fn probe(
    State(state): State<Arc<AppState>>,
    Path(node): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let request_id = request_id::of(&headers).unwrap_or_default();
    if !body.is_empty() {
        return error::response(Code::BodyInvalid, PROBE_TAKES_NO_BODY, request_id);
    }
    let Some(federation) = state.federation() else {
        return error::fixed(Code::NotImplemented, request_id);
    };
    let snapshot = federation.snapshot();
    let Some(node) = node
        .parse::<NodeId>()
        .ok()
        .and_then(|id| snapshot.node(&id))
    else {
        return error::fixed(Code::NotFound, request_id);
    };
    let targets: Vec<&Endpoint> = snapshot
        .endpoints_of(node.id())
        .filter(|endpoint| endpoint.status() == EndpointStatus::Active)
        .collect();
    if targets.is_empty() {
        return error::fixed(Code::NoDestination, request_id);
    }
    match probed(&federation, &targets).await {
        Ok(mut endpoints) => {
            endpoints.sort_by(|a, b| a.endpoint.cmp(&b.endpoint));
            Json(ProbeReport {
                replica: state.replica().to_string(),
                node: node.id().as_str().to_owned(),
                endpoints,
            })
            .into_response()
        }
        Err(Unprobed) => error::fixed(Code::Internal, request_id),
    }
}

/// The probe could not be sent or could not tell what became of a
/// request; the cause is logged where it was met.
#[derive(Debug)]
struct Unprobed;

/// Sends each of `targets` the `OPTIONS` of its service root and returns
/// what each showed, recorded as every member request is.
///
/// # Errors
///
/// [`Unprobed`] when the gateway cannot convey itself, when the budget
/// cannot be represented, or when a request's task did not finish.
async fn probed(
    federation: &Federation,
    targets: &[&Endpoint],
) -> Result<Vec<ProbedEndpoint>, Unprobed> {
    let outbound = OutboundId::mint();
    let logged = outbound.to_string();
    let conveyance = crate::conveyed::gateway(federation.signer()).map_err(|unconveyed| {
        tracing::error!(
            error = %unconveyed,
            request_id = logged,
            "the node probe could not convey the gateway, so nothing was sent"
        );
        Unprobed
    })?;
    let budget = Deadlines::from(federation, Instant::now()).ok_or_else(|| {
        tracing::error!(
            request_id = logged,
            "the node probe's deadline cannot be represented"
        );
        Unprobed
    })?;
    let sent = fan_out::each(
        federation,
        targets,
        (&budget, outbound, &conveyance),
        &logged,
        |client, options| async move { client.ask_options(&options).await },
    )
    .instrument(tracing::info_span!("node_probe", members = targets.len()))
    .await
    .map_err(|unfinished| {
        tracing::error!(
            error = %crate::chain(&unfinished),
            request_id = logged,
            "the node probe could not tell what became of every endpoint"
        );
        Unprobed
    })?;
    let mut endpoints = Vec::with_capacity(targets.len());
    for (endpoint, (asked, latency_ms)) in targets.iter().zip(sent) {
        let reached = fan_out::contact(&asked, |asked| match asked {
            Ok(asked) => asked.contact,
            Err(_unsent) => Contact::Unsent,
        });
        if let Asked::Ended(Err(unsent)) = &asked {
            tracing::warn!(
                endpoint = %endpoint.id(),
                error = %crate::chain(unsent),
                request_id = logged,
                "the node probe was not sent to an endpoint"
            );
        }
        let outcome = fan_out::settled(asked, latency_ms, |asked, latency_ms| match asked {
            Ok(asked) => asked.outcome,
            Err(_unsent) => fan_out::not_sent(latency_ms),
        });
        fan_out::observed(federation, endpoint.id(), reached, &outcome);
        endpoints.push(ProbedEndpoint {
            endpoint: endpoint.id().as_str().to_owned(),
            state: of_contact(reached).unwrap_or(Observed::Unknown),
            status: match reached {
                Contact::Answered(status) => Some(status.as_u16()),
                _ => None,
            },
            latency_ms: outcome.latency_ms().unwrap_or(latency_ms),
        });
    }
    tracing::info!(
        endpoints = endpoints.len(),
        request_id = logged,
        "an operator probed a node"
    );
    Ok(endpoints)
}

#[cfg(test)]
mod tests {
    use super::{EndpointTimes, Observed, worst};

    fn endpoint(state: Observed) -> EndpointTimes {
        EndpointTimes {
            endpoint: "node-a-pub".to_owned(),
            suspended: false,
            state,
            times: None,
            last_answer: None,
            series: Vec::new(),
        }
    }

    #[test]
    fn a_node_is_as_bad_as_its_worst_observed_endpoint() {
        let endpoints = [
            endpoint(Observed::Up),
            endpoint(Observed::Down),
            endpoint(Observed::Failing),
        ];
        assert_eq!(Observed::Down, worst(endpoints.iter()));
    }

    #[test]
    fn an_endpoint_nobody_asked_hides_nothing_the_others_showed() {
        let endpoints = [endpoint(Observed::Unknown), endpoint(Observed::Up)];
        assert_eq!(Observed::Up, worst(endpoints.iter()));
        assert_eq!(Observed::Unknown, worst([].iter()));
    }
}
