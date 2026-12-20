// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The answer to a federated query: its modes read from the request, the
//! patient resolved and the fan-out run under one budget, and the
//! `RESULT_SET` built with its provenance, or the error answer naming why
//! there is none (§4, §9, §11).
//!
//! A server error is logged under the gateway's own id, never the client's
//! free-text request id, and no answer quotes the query, a parameter value
//! or a header value (§5.4.3).
//!
//! The planning of the targets, the patient confinement, the fan-out and the
//! rows of the `RESULT_SET` each have a module of their own.

pub(super) mod confinement;
pub(super) mod fan_out;
pub(super) mod planning;
pub(super) mod recorded;
mod result;
pub(super) mod trc;

use std::time::{Duration, Instant};

use axum::Json;
use axum::response::{IntoResponse, Response};
use ferrofed_engine::conveyance::Conveyance;
use ferrofed_engine::fanout::{Budget, Completion, FanOutError};
use ferrofed_engine::outbound_id::OutboundId;
use ferrofed_identity::role::behalf::OnBehalfOf;
use ferrofed_identity::role::consent::Requester;
use ferrofed_identity::session::SessionKey;
use http::{HeaderMap, HeaderValue, StatusCode};
use openehr_federation::aql::refusal::Refusal;
use openehr_federation::dedup::DedupMode;
use openehr_its::rest::generated::query::ResultSet;
use openehr_its::rest::runtime::ApiError;

use crate::access::{Accessed, NoAccess};
use crate::error::{self, Code};
use crate::facade::accessed;
use crate::facade::provenance::{Dispatch, Provenance};
use crate::facade::request::{Arrived, Submitted, read};
use crate::facade::{
    cells, completeness, confined, consent, dedup, intake, plan, prefer, scoped, target,
};
use crate::federation::Federation;
use ferrofed_operator_api::query::StoredRef;

/// Runs the federated query `submitted` and answers it (§7, §9, §11).
pub(crate) async fn answer(
    federation: &Federation,
    arrived: Arrived<'_>,
    submitted: Submitted<'_>,
) -> Response {
    let Arrived {
        headers,
        request_id,
        outbound,
        conveyance,
        started,
        session,
        requester,
        on_behalf,
        trc,
    } = arrived;
    let completion = match completeness::of(headers, federation.best_effort()) {
        Ok(completion) => completion,
        Err(error) => return Failure::Completeness(error).respond(request_id, outbound),
    };
    let dedup = match dedup::of(headers) {
        Ok(mode) => mode,
        Err(error) => return Failure::Dedup(error).respond(request_id, outbound),
    };
    let configured = federation.budget();
    let wait = prefer::wait(headers);
    let budget = wait.map_or(configured, |wait| configured.shortened_to(wait));
    let (name, stored) = match &submitted {
        Submitted::Body(_) | Submitted::Query { .. } => (None, None),
        Submitted::Stored { name, version, .. } => (
            Some((*name).clone()),
            version.as_ref().map(|version| StoredRef {
                name: name.to_string(),
                version: version.to_string(),
            }),
        ),
    };
    let asked = recorded::Asked::of(
        on_behalf,
        (outbound.to_string(), started),
        stored,
        u64::try_from(budget.overall().as_millis()).unwrap_or(u64::MAX),
    );
    let query = Query {
        sent: submitted,
        headers,
        completion,
        dedup,
        budget,
        started,
        outbound,
        conveyance,
        session,
        requester,
        on_behalf,
        trc,
    };
    match federate(federation, query).await {
        Ok((status, mut result_set, provenance, accessed, shown)) => {
            let shown = shown.with_rows(result_set.rows.len());
            let (at, record) = recorded::record(asked, (status, None), shown);
            federation.queries().record(at, record);
            // NOTE: §12.7, N44: the answer to a stored query names the gateway's definition.
            result_set.name = name;
            let mut response = (status, Json(result_set)).into_response();
            if let Some(applied) = wait.filter(|_| budget != configured) {
                applied_wait(&mut response, applied);
            }
            // NOTE: Regulation (EU) 2025/327 Annex II 3.2: the gate stores the record before
            // the answer leaves, and admits an answer with none only when no node was sent it.
            if let Some(accessed) = accessed {
                response.extensions_mut().insert(accessed);
            } else {
                response.extensions_mut().insert(NoAccess);
            }
            provenance.stamp(response)
        }
        Err(failure) => {
            let code = failure.code();
            let shown = recorded::Shown::default();
            let (at, record) = recorded::record(asked, (code.status(), Some(code)), shown);
            federation.queries().record(at, record);
            failure.respond(request_id, outbound)
        }
    }
}

/// Names the `wait` that set the budget in `Preference-Applied` (RFC 7240
/// §3).
#[expect(
    clippy::expect_used,
    reason = "`wait=` followed by decimal digits is always a valid header value"
)]
fn applied_wait(response: &mut Response, wait: Duration) {
    let value = HeaderValue::try_from(format!("wait={}", wait.as_secs()))
        .expect("`wait=` and digits should be a valid header value");
    response
        .headers_mut()
        .insert(prefer::PREFERENCE_APPLIED, value);
}

/// Why a federated query has no `RESULT_SET` to answer with.
#[derive(Debug, thiserror::Error)]
pub(crate) enum Failure {
    /// The request body is not an ITS-REST `AdhocQueryExecute`.
    #[error("the request body is not an ITS-REST ad hoc query")]
    Body,
    /// The query string is not an ITS-REST ad hoc query.
    // NOTE: §5.4.3, the decoder's message may name a query parameter the client
    // chose, so the answer carries a fixed message.
    #[error("the query string is not an ITS-REST ad hoc query")]
    Query(#[source] ApiError),
    /// The completeness header is refused.
    #[error(transparent)]
    Completeness(#[from] completeness::CompletenessError),
    /// The dedup header is refused.
    #[error(transparent)]
    Dedup(#[from] dedup::DedupError),
    /// A query parameter is not an AQL literal.
    #[error(transparent)]
    Parameter(#[from] intake::IntakeError),
    /// The query is refused before anything is dispatched.
    #[error(transparent)]
    Refused(#[from] Refusal),
    /// The directive or a targeting header names what the registry does not
    /// know, or two of them select different node sets (§8.4.1).
    #[error(transparent)]
    Target(#[from] target::TargetError),
    /// The fan-out could not be planned.
    #[error("the federated query could not be planned")]
    Plan(#[source] plan::TargetsError),
    /// The query is scoped to one `ehr_id`, and the order of §12.5.1 names
    /// no one member that owns it.
    #[error(transparent)]
    Routed(#[from] scoped::Unrouted),
    /// The caller's grant is confined to one patient, and the query names no
    /// patient, or reaches a `{node, ehr_id}` pair outside that patient's
    /// (§5.2, §12.5).
    #[error(
        "the query reaches beyond the patient the access token's patient/ grant is confined to, or names no patient (§5.2, §12.5)"
    )]
    Confined,
    /// The caller's grant is confined to one patient, and the patient the
    /// query names could not be checked against it at the bound member
    /// (§5.2, §11.2).
    #[error(transparent)]
    Unconfirmed(confined::Unconfined),
    /// A national contact point's query names no patient and is scoped to
    /// no `ehr_id`, or reads beyond its one `EHR`, so no TRC binds it (eHDSI
    /// XCA Profile 8.0.1 §4.2.1).
    #[error("{}", Code::TrcUnbound.message())]
    Unbound,
    /// A national contact point's query names another patient than its
    /// TRC's, reaches a pair outside that patient's, or is sent to no
    /// member: the one answer a subject no member may be read for gets
    /// (eHDSI XCA Profile 8.0.1 §4.2.1, §4.2.2).
    #[error("{}", Code::SubjectUnavailable.message())]
    NoData,
    /// Node selection left no registry member in scope, so the request
    /// resolves to no destination (§11.2, §11.3).
    #[error(
        "no registry member is in scope for this request, so it cannot be resolved to any destination (§11.2, §11.3)"
    )]
    NoDestination,
    /// The fan-out failed on the gateway's side.
    #[error("the federated query could not be dispatched")]
    FanOut(#[source] FanOutError),
    /// A node's rows do not match the query it was sent.
    #[error("a node answered rows that do not match the dispatched query")]
    Cells(#[source] cells::CellError),
    /// The envelope could not be encoded.
    #[error("the federated answer could not be encoded")]
    Envelope(#[source] openehr_federation::error::WireError),
}

impl Failure {
    /// The code of this failure, which names its status (§11.2).
    pub(crate) fn code(&self) -> Code {
        match self {
            Self::Body | Self::Query(_) => Code::BodyInvalid,
            Self::Completeness(completeness::CompletenessError::NotOffered) => {
                Code::PartialUnsupported
            }
            Self::Completeness(
                completeness::CompletenessError::Repeated | completeness::CompletenessError::Value,
            ) => Code::CompletenessInvalid,
            Self::Dedup(_) => Code::DedupInvalid,
            Self::Parameter(_) => Code::ParameterInvalid,
            Self::Refused(refusal) => Code::Refused(refusal.into()),
            Self::Target(error) => error.code(),
            Self::Plan(plan::TargetsError::Patient(_)) => Code::PatientInvalid,
            Self::Routed(unrouted) => unrouted.code(),
            Self::Confined => Code::PatientConfinement,
            Self::Unbound => Code::TrcUnbound,
            Self::NoData => Code::SubjectUnavailable,
            Self::Unconfirmed(_) => Code::PatientContextUnavailable,
            Self::NoDestination => Code::NoDestination,
            // NOTE: §11.1, a node row the gateway cannot use is a node-error
            // at dispatch, so one reaching the cells is the gateway's fault.
            Self::Plan(_) | Self::FanOut(_) | Self::Cells(_) | Self::Envelope(_) => Code::Internal,
        }
    }

    /// The error answer of this failure, naming the exchange id `request_id`.
    ///
    /// The message is the failure's display text, which locates a fault and
    /// never quotes the query, a parameter value or a header value (§5.4.3).
    /// A server error is logged under `outbound`, the id the request line
    /// records, and never under the client's free-text `request_id`.
    pub(crate) fn respond(self, request_id: &str, outbound: OutboundId) -> Response {
        let code = self.code();
        if code.status().is_server_error() {
            tracing::error!(
                code = code.as_str(),
                error = %crate::chain(&self),
                request_id = %outbound,
                "the federated query failed"
            );
        }
        error::response(code, self.to_string(), request_id)
    }
}

/// One federated query, as the façade read it from the request.
#[derive(Debug)]
struct Query<'a> {
    /// What the request sent.
    sent: Submitted<'a>,
    /// The request headers, which may name the node set (§8.4).
    headers: &'a HeaderMap,
    /// The completion strategy the request selects (§11.4).
    completion: Completion,
    /// The dedup mode the request selects (§10).
    dedup: DedupMode,
    /// The effective budget: the configured one, shortened by the client's
    /// `Prefer: wait` (§11.5).
    budget: Budget,
    /// When the request arrived, the instant the overall budget runs from.
    started: Instant,
    /// The gateway's id of the request: the one every node receives and the
    /// security events record, never the client's.
    outbound: OutboundId,
    /// Whom the request is on behalf of, conveyed to every node (§13.1, N24).
    conveyance: &'a Conveyance,
    /// The client session the resolution bindings belong to.
    session: Option<&'a SessionKey>,
    /// Who asks for the data, as the verified caller's token states it.
    requester: Option<&'a Requester>,
    /// The verified caller every identity exchange is made for.
    on_behalf: &'a OnBehalfOf,
    /// The patient a national contact point's treatment relationship
    /// confirmation binds, which the query is held to.
    trc: Option<&'a crate::facade::trc::Binding>,
}

impl<'a> Query<'a> {
    /// The request this query arrived on, as the `ehr_id`-scoped routing
    /// reads it ([`scoped::routed`]).
    fn scope(&self) -> scoped::Scoped<'a> {
        scoped::Scoped {
            headers: self.headers,
            session: self.session,
            budget: self.budget,
            started: self.started,
            outbound: self.outbound,
            conveyance: self.conveyance,
            trc: self.trc,
        }
    }
}

/// What a federated query answered: the status, the `RESULT_SET`, the
/// endpoints the answer names as having acted for it (§7a.3, N31), the
/// access it recorded, and what the operator's record of it shows.
type Federated = (
    StatusCode,
    ResultSet,
    Provenance,
    Option<Accessed>,
    recorded::Shown,
);

/// Runs one federated query and returns what it answered ([`Federated`]).
///
/// Resolution and the fan-out share one overall budget, which runs from the
/// request's arrival, so the gateway answers within its declared budget
/// (§11.5). The `{node, ehr_id}` set a resolution produces is held as the
/// session's resolution bindings (§12.5.1 step 2); without a
/// session there is nothing to scope them to, and none is held.
async fn federate(federation: &Federation, query: Query<'_>) -> Result<Federated, Failure> {
    let scope = query.scope();
    let Query {
        sent,
        headers,
        completion,
        dedup,
        budget,
        started,
        outbound,
        conveyance,
        session,
        requester,
        on_behalf,
        trc,
    } = query;
    let logged = outbound.to_string();
    let request_id = logged.as_str();
    let stored = sent.stored_name().map(ToString::to_string);
    let (request, named, analysis) =
        read(federation, (sent, headers), (completion, dedup), request_id)?;
    let deadline = started
        .checked_add(budget.overall())
        .ok_or(Failure::FanOut(FanOutError::Clock))?;
    let relayed = (trc, conveyance.relayed());
    trc::analysed(relayed, &analysis, request_id)?;
    let caller = (conveyance, on_behalf);
    confinement::confine(federation, caller, &analysis, (deadline, request_id)).await?;
    let routed = scoped::routed(federation, &analysis, named.as_ref(), scope).await?;
    let selection = plan::Selection::of(named.as_ref(), routed.map(|owner| owner.endpoint.id()));
    let disclosed = federation.discloses_consent_to(conveyance);
    let (targets, subject) = planning::targeted(
        federation,
        (&analysis, selection),
        consent::Asking::new(requester, on_behalf, outbound),
        (
            deadline,
            disclosed,
            federation.sets_aside_consent_for(conveyance),
        ),
    )
    .await?;
    confinement::held_within(federation, conveyance, (&analysis, &targets), request_id)?;
    trc::planned(relayed, federation, (&analysis, &targets), request_id)?;
    if targets.plan.has_no_destination() {
        return Err(Failure::NoDestination);
    }
    planning::remember(federation, session, &targets);
    let attributes = analysis.attributes();
    let plan = planning::planned(
        disclosed,
        targets.plan,
        &analysis,
        (completion, dedup, attributes.clone()),
    );
    let (plan, reached) = accessed::reading(federation, plan, &analysis);
    let dispatch = Dispatch::of(routed, &plan);
    let mut answer = fan_out::dispatched(
        federation,
        plan,
        budget,
        (started, conveyance, outbound),
        request_id,
    )
    .await?;
    let status = fan_out::settled(answer.status(), targets.resolution_failed, completion);
    let acting = dispatch.provenance(federation.snapshot(), answer.federation(), status);
    let meta = accessed::kept(federation, &answer);
    if status != StatusCode::OK {
        answer.withhold();
    }
    let shown = recorded::Shown::of(federation, &answer, (&request, &analysis, stored.is_some()));
    let provenance = answer.attributes().to_vec();
    let mut result_set = answer
        .into_result_set(Some(request.q.clone()), Some(analysis.columns().to_vec()))
        .map_err(Failure::Envelope)?;
    let added = cells::Added {
        subject,
        attributes: &attributes,
        values: &provenance,
    };
    result::reinjected(&mut result_set, status, &targets.sources, &added)?;
    let accessed = federation.access_log().zip(meta).and_then(|(log, kept)| {
        let answered = accessed::Answered {
            request: &request,
            stored: stored.as_deref(),
            analysis: &analysis,
            resolved: &targets.resolved,
            routed: routed.map(|owner| owner.endpoint.id().as_str()),
            federation: &kept.0,
            sent: &kept.1,
            reached: reached.as_deref(),
            rows: &result_set.rows,
            status,
            set_aside: &targets.set_aside,
        };
        accessed::query(log, federation.snapshot(), &answered)
    });
    Ok((status, result_set, acting, accessed, shown))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{Failure, cells, completeness, dedup, plan, target};
    use crate::error::Code;
    use ferrofed_engine::fanout::FanOutError;
    use ferrofed_identity::role::patient::PatientRefError;
    use http::StatusCode;
    use openehr_federation::aql::refusal::Refusal;
    use openehr_its::rest::runtime::ApiError;

    #[test]
    fn each_failure_answers_its_code_and_status() {
        let table = [
            (Failure::Body, "body-invalid", StatusCode::BAD_REQUEST),
            (
                Failure::Query(ApiError::BadRequest(
                    "the required query parameter `q` is missing".to_owned(),
                )),
                "body-invalid",
                StatusCode::BAD_REQUEST,
            ),
            (
                Failure::Completeness(completeness::CompletenessError::Value),
                "completeness-invalid",
                StatusCode::BAD_REQUEST,
            ),
            (
                Failure::Completeness(completeness::CompletenessError::Repeated),
                "completeness-invalid",
                StatusCode::BAD_REQUEST,
            ),
            (
                Failure::Completeness(completeness::CompletenessError::NotOffered),
                "partial-unsupported",
                StatusCode::BAD_REQUEST,
            ),
            (
                Failure::Dedup(dedup::DedupError::Value),
                "dedup-invalid",
                StatusCode::BAD_REQUEST,
            ),
            (
                Failure::Dedup(dedup::DedupError::Repeated),
                "dedup-invalid",
                StatusCode::BAD_REQUEST,
            ),
            (
                Failure::Refused(Refusal::OffsetUnsupported),
                "offset-unsupported",
                StatusCode::BAD_REQUEST,
            ),
            (
                Failure::Target(target::TargetError::UnknownEndpoint {
                    by: target::Mechanism::EndpointHeader,
                    position: 1,
                    at: None,
                }),
                "endpoint-unknown",
                StatusCode::BAD_REQUEST,
            ),
            (
                Failure::Target(target::TargetError::UnknownOrganisation {
                    by: target::Mechanism::OrganisationDirective,
                    position: 1,
                    at: None,
                }),
                "organisation-unknown",
                StatusCode::BAD_REQUEST,
            ),
            (
                Failure::Target(target::TargetError::Empty(
                    target::Mechanism::OrganisationHeader,
                )),
                "organisation-unknown",
                StatusCode::BAD_REQUEST,
            ),
            (
                Failure::Target(target::TargetError::Conflict {
                    first: target::Selected {
                        by: target::Mechanism::EndpointDirective,
                        endpoints: BTreeSet::new(),
                    },
                    second: target::Selected {
                        by: target::Mechanism::OrganisationHeader,
                        endpoints: BTreeSet::new(),
                    },
                }),
                "targeting-conflict",
                StatusCode::BAD_REQUEST,
            ),
            (
                Failure::Plan(plan::TargetsError::Patient(PatientRefError::EmptyNamespace)),
                "patient-invalid",
                StatusCode::BAD_REQUEST,
            ),
            (
                Failure::FanOut(FanOutError::Clock),
                "internal",
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
            (
                Failure::Cells(cells::CellError::NoSubject),
                "internal",
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
        ];
        for (failure, code, status) in table {
            let answered: Code = failure.code();
            assert_eq!(code, answered.as_str(), "{failure:?}");
            assert_eq!(status, answered.status(), "{failure:?}");
        }
    }
}
