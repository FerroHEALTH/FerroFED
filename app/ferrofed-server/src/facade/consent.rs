// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Step-1 consent pre-filter as every patient route applies it: the
//! federated query and the read of an EHR by subject (N27a, §13.2.1).
//!
//! The pre-filter is asked about the candidates that localization left, before
//! resolution. A candidate it denies is never sent a request, and is resolved
//! only where the deployment does not disclose consent exclusions, so it is
//! answered for as any member the cross-reference does not know the patient
//! at; a candidate it does not deny is asked, and its node checks consent
//! itself (N26, N27, §14.3). A pre-filter that cannot answer leaves every
//! candidate to its node ([`ON_UNAVAILABLE`]), and the outage is made visible
//! three ways: in the answer's `meta.federation.consent.error` where the route
//! has one, as the pre-filter's state on `GET {base}/operator/dependencies`, and in the
//! pre-filter call metrics. No specification names a carrier for the outage;
//! the `meta.federation` member mirrors the localizer's of §14.1, as our own
//! design.

use std::collections::BTreeSet;
use std::time::Instant;

use ferrofed_engine::outbound_id::OutboundId;
use ferrofed_identity::role::behalf::OnBehalfOf;
use ferrofed_identity::role::consent::{ConsentDecision, ConsentError, ON_UNAVAILABLE, Requester};
use ferrofed_identity::role::patient::PatientRef;
use ferrofed_operator_api::consent::{ConsentOutcome, ConsentRecord};
use ferrofed_registry::id::NodeId;
use jiff::Timestamp;
use openehr_federation::outcome::ErrorDetail;
use tracing::Instrument as _;

use super::answer::recorded::caller_named;
use crate::federation::Federation;
use crate::health::dependencies;

/// What the consent pre-filter decided about one request's candidates.
#[derive(Debug, Default)]
pub(crate) struct Prefiltered {
    /// The candidates it denied, none of which is sent a request: each is
    /// `consent-denied` with no `latency_ms` (N27a, N40), or reported as a
    /// member without the patient where the deployment does not disclose
    /// consent exclusions.
    pub(crate) denied: BTreeSet<NodeId>,
    /// The candidates it denied whose denial was set aside for an emergency
    /// purpose (`[federation.consent] emergency = "pass-to-node"`), each
    /// asked as any other candidate and named in the access record alone.
    pub(crate) set_aside: BTreeSet<NodeId>,
    /// Why it could not answer, when it could not.
    pub(crate) unavailable: Option<ErrorDetail>,
}

impl Prefiltered {
    /// This decision, its denials set aside when `set_aside` holds: each
    /// denied candidate moves to [`Prefiltered::set_aside`] and is asked.
    fn setting_aside(self, set_aside: bool) -> Self {
        if !set_aside || self.denied.is_empty() {
            return self;
        }
        // NOTE: Regulation (EU) 2025/327 Art 11(5), N26, N27, N27a: the deployment chose to leave
        // an emergency request to each node, which decides; the event names a count, never a value.
        tracing::warn!(
            members = self.denied.len(),
            "the consent pre-filter's denials were set aside for an emergency purpose; each member is asked"
        );
        Self {
            denied: BTreeSet::new(),
            set_aside: self.denied,
            unavailable: self.unavailable,
        }
    }
}

/// Who asks the pre-filter, and the request the operator's record names its
/// decision by.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Asking<'a> {
    /// The requester the verified caller's token states, when it states one.
    pub(crate) requester: Option<&'a Requester>,
    /// The verified caller, whose client and purposes the record names.
    pub(crate) on_behalf: &'a OnBehalfOf,
    /// The gateway's id for the request, which the query record shares.
    pub(crate) outbound: OutboundId,
}

impl<'a> Asking<'a> {
    /// The pre-filter asked for `requester`, verified as `on_behalf`, about the
    /// request `outbound`.
    pub(crate) const fn new(
        requester: Option<&'a Requester>,
        on_behalf: &'a OnBehalfOf,
        outbound: OutboundId,
    ) -> Self {
        Self {
            requester,
            on_behalf,
            outbound,
        }
    }
}

/// Asks the federation's consent pre-filter which of `candidates` may not be
/// asked about `patient` on behalf of the requester `asking` names, the
/// verified caller as its token states it, before `deadline`, and records
/// what it showed of itself on the health record, in the metrics and in the
/// operator's record of its decisions ([`crate::consent_log`]).
///
/// Without a configured pre-filter, or with no candidate, nothing is asked,
/// nothing is denied and nothing is recorded. Only a candidate can be
/// denied: a member the pre-filter names that was never a candidate is left
/// as it is. When `set_aside` holds, the pre-filter is asked all the same
/// and every candidate it denies is set aside ([`Prefiltered::set_aside`]).
pub(crate) async fn prefilter(
    federation: &Federation,
    (patient, asking): (&PatientRef, Asking<'_>),
    candidates: &[NodeId],
    (deadline, set_aside): (Instant, bool),
) -> Prefiltered {
    let Some(decided) = asked(
        federation,
        (patient, asking.requester),
        candidates,
        deadline,
    )
    .await
    else {
        return Prefiltered::default();
    };
    let decided = decided.setting_aside(set_aside);
    recorded(federation, asking, candidates, &decided);
    decided
}

/// Adds the decision `decided` about `candidates`, which `asking` asked for,
/// to the operator's record: every decision counts, and one that refused,
/// excluded or was set aside is kept with the members it named.
// NOTE: no specification governs this: our own design; the pre-filter excludes member by member
// (N27a) and never fails a query (N6), so "refused" means it denied every candidate.
fn recorded(
    federation: &Federation,
    asking: Asking<'_>,
    candidates: &[NodeId],
    decided: &Prefiltered,
) {
    let log = federation.consent_decisions();
    let at = Timestamp::now();
    let (outcome, nodes) = if !decided.set_aside.is_empty() {
        (ConsentOutcome::Emergency, &decided.set_aside)
    } else if decided.denied.is_empty() {
        log.decided(at);
        return;
    } else if candidates
        .iter()
        .all(|member| decided.denied.contains(member))
    {
        (ConsentOutcome::Refused, &decided.denied)
    } else {
        (ConsentOutcome::Excluded, &decided.denied)
    };
    let (client, purposes) = caller_named(asking.on_behalf);
    log.record(
        at,
        ConsentRecord {
            query_id: asking.outbound.to_string(),
            at: at.to_string(),
            client,
            purposes,
            outcome,
            nodes: nodes.iter().map(ToString::to_string).collect(),
            candidates: u64::try_from(candidates.len()).unwrap_or(u64::MAX),
        },
    );
}

/// What the pre-filter decided about `candidates`, as [`prefilter`] asks it,
/// or `None` when it was not asked: no pre-filter is configured, or there is
/// no candidate.
async fn asked(
    federation: &Federation,
    (patient, requester): (&PatientRef, Option<&Requester>),
    candidates: &[NodeId],
    deadline: Instant,
) -> Option<Prefiltered> {
    let prefilter = federation.consent_prefilter()?;
    if candidates.is_empty() {
        return None;
    }
    let span = tracing::info_span!("consent_prefilter", members = candidates.len());
    let decision = prefilter
        .prefilter(patient, requester, candidates, deadline)
        .instrument(span)
        .await;
    if let Some(observed) = dependencies::of_consent(&decision) {
        federation.dependencies().consent(observed);
    }
    federation.requests().prefiltered(&decision);
    Some(match decision {
        ConsentDecision::Denied(refused) => Prefiltered {
            denied: among(refused, candidates),
            set_aside: BTreeSet::new(),
            unavailable: None,
        },
        ConsentDecision::NoSignal => Prefiltered::default(),
        ConsentDecision::NotAsked(reason) => {
            // NOTE: N26, N27, N27a, §13.2.1: a pre-filter that did not ask carries no consent
            // signal, so every candidate is asked; the event names the closed reason only.
            tracing::debug!(
                reason = reason.as_str(),
                "the consent pre-filter did not ask its service; every candidate is asked"
            );
            Prefiltered::default()
        }
        ConsentDecision::Unavailable(failure) => {
            // NOTE: N26, N27, N27a, §13.2.1: no consent signal leaves the node as the sole
            // gate, so every candidate is asked; the event names the failure, never a value.
            tracing::warn!(
                error = %failure,
                policy = ON_UNAVAILABLE,
                "the consent pre-filter could not answer; every candidate is asked"
            );
            Prefiltered {
                denied: BTreeSet::new(),
                set_aside: BTreeSet::new(),
                unavailable: Some(unanswered(&failure)),
            }
        }
        ConsentDecision::Partial { denied, failure } => {
            // NOTE: N26, N27, N27a, §13.2.1: a candidate the pre-filter could not answer
            // for has no consent signal, so it is asked and its node is the sole gate.
            tracing::warn!(
                error = %failure,
                policy = ON_UNAVAILABLE,
                denied = denied.len(),
                "the consent pre-filter could not answer for every candidate; the others are asked"
            );
            Prefiltered {
                denied: among(denied, candidates),
                set_aside: BTreeSet::new(),
                unavailable: Some(unanswered(&failure)),
            }
        }
    })
}

/// The members of `refused` that are candidates.
fn among(refused: BTreeSet<NodeId>, candidates: &[NodeId]) -> BTreeSet<NodeId> {
    refused
        .into_iter()
        .filter(|member| candidates.contains(member))
        .collect()
}

/// The `consent.error` of a pre-filter that could not answer for `failure`.
fn unanswered(failure: &ConsentError) -> ErrorDetail {
    ErrorDetail::Text(format!(
        "the consent pre-filter could not answer: {failure}"
    ))
}
