// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The document search on the FHIR face (MyHealth@EU `NCPeH` API 10.0.0-ci,
//! `CapabilityStatementMyHealthEu`; [`ferrofed_eehrxf::bundles`]).
//!
//! `GET {fhir-base}/Bundle?patient.identifier=system|value`, or
//! `patient=Patient/{id}` with `[store]`, lists the patient's documents as
//! the document list does ([`super::list::found`]), reads each at the URL
//! its entry names, as a client following the list would (the summary
//! written on request through `Patient/$summary`, every other document
//! through `Binary/{token}`), and answers every FHIR document `Bundle`
//! among them that `identifier` selects. A document that is no FHIR
//! document, such as an original PDF, is no `Bundle` and is left out; one
//! whose read failed is named in an `outcome` entry. The request's one
//! access record names every member the list and each read reached. Reading
//! the documents the list names is our own design: the guide defines
//! neither parameter.

use std::ops::ControlFlow;
use std::sync::Arc;
use std::time::Instant;

use axum::response::Response;
use ferrofed_eehrxf::bundles::{self, RESOURCE};
use ferrofed_eehrxf::face::{self, SummaryRequest};
use ferrofed_eehrxf::list::{self as entries, ListRequest};
use ferrofed_eehrxf::prescriptions::SearchRequest;
use fhir_types::codec::Value;
use fhir_types::r4::operation_outcome::OperationOutcome;
use fhir_types::r4::resource::{Resource, UnknownResource};
use http::{StatusCode, Uri};

use super::admission::{Admitted, Asked};
use super::list::{Lists, Mode};
use super::trc::Service;
use super::written::{Outcomes, minted_urn};
use super::{UNADMITTED, attach};
use crate::access::Accessed;
use crate::facade::request::Arrived;
use crate::facade::summary::{self as gathered, Scope};
use crate::fhir_wire::fhir_json;

/// The most bytes of one document the search reads.
// NOTE: no specification governs this: our own design; one document of one patient, far
// below this bound.
const DOCUMENT_LIMIT: usize = 64 * 1024 * 1024;

/// What an access record names the search by.
const OPERATION: &str = "Bundle";

/// `GET {fhir-base}/Bundle`.
pub(super) async fn search(asked: Asked, uri: Uri) -> Response {
    let lists = Lists::declared(&asked);
    super::searched(
        (&asked, Instant::now()),
        bundles::search(uri.query()),
        UNADMITTED,
        |_| ControlFlow::Continue(()),
        async |read, admitted, arrived| {
            let federation = &admitted.federation;
            let store = asked.state.store().map(AsRef::as_ref);
            let (system, value) = match super::list::patient_of(
                store,
                (admitted, &arrived),
                (read.subject(), Mode::Search),
                Service::PatientSummary,
            )
            .await
            {
                Ok(named) => named,
                Err(answer) => return answer,
            };
            let patient = (system.as_str(), value.as_str());
            let identifier = format!("{system}|{value}");
            let every: String = url::form_urlencoded::Serializer::new(String::new())
                .append_pair("patient.identifier", &identifier)
                .finish();
            // NOTE: a query the face itself writes of a resolved patient reads as a list.
            let Ok(every) = ListRequest::from_query(Some(&every)) else {
                return crate::error::fixed(crate::error::Code::Internal, admitted.request_id);
            };
            match gathered::gather(
                Arc::clone(federation),
                arrived,
                patient,
                (Scope::List, lists.wanted(&every)),
            )
            .await
            {
                Ok(gathered) => {
                    let listed = super::list::found(
                        store,
                        (admitted, arrived),
                        (&gathered, &every, Mode::Search),
                        patient,
                    )
                    .await;
                    followed(admitted, arrived, listed, read).await
                }
                Err(unsummarised) => super::list::ungathered(
                    federation,
                    unsummarised,
                    (patient, Scope::List),
                    (
                        || fhir_json(StatusCode::OK, &face::searchset(Vec::new(), Vec::new())),
                        (admitted.request_id, admitted.outbound),
                    ),
                ),
            }
        },
    )
    .await
}

/// The `searchset` of the documents the list `listed` names that `read`
/// selects, each read at the URL its entry names.
async fn followed(
    admitted: &Admitted<'_>,
    arrived: Arrived<'_>,
    mut listed: Response,
    read: &SearchRequest,
) -> Response {
    let accessed = listed.extensions_mut().remove::<Accessed>();
    if listed.status() != StatusCode::OK {
        attach(&mut listed, accessed);
        return listed;
    }
    let searchset = match body(listed).await {
        Ok(searchset) => searchset,
        Err(reason) => {
            tracing::error!(
                request_id = admitted.logged,
                reason,
                "the list did not read"
            );
            return crate::error::fixed(crate::error::Code::Internal, admitted.request_id);
        }
    };
    let (mut matches, mut outcomes, mut reads) = (Vec::new(), Outcomes::new(), Vec::new());
    let now = jiff::Timestamp::now();
    for entry in searchset
        .get("entry")
        .and_then(Value::as_array)
        .unwrap_or_default()
    {
        let mode = entry.pointer_str("/search/mode");
        let Some(resource) = entry.get("resource") else {
            continue;
        };
        if mode == Some("outcome") {
            // NOTE: an outcome entry the list wrote reads back as one; any other is none to carry.
            let outcome = serde_json::to_vec(resource)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<OperationOutcome>(&bytes).ok());
            outcomes.extend(outcome.map(|outcome| (minted_urn(), outcome)));
            continue;
        }
        let Some(url) = resource.pointer_str("/content/0/attachment/url") else {
            continue;
        };
        let mut answer = document(admitted, arrived, url).await;
        reads.extend(answer.extensions_mut().remove::<Accessed>());
        let custodian = resource
            .pointer_str("/custodian/display")
            .unwrap_or("a member");
        match (answer.status(), body(answer).await) {
            (StatusCode::OK, Ok(bundle)) => {
                if bundles::is_document(&bundle) && read.selects(&bundle, now) {
                    matches.push((
                        minted_urn(),
                        Resource::Unknown(UnknownResource {
                            resource_type: RESOURCE.to_owned(),
                            body: bundle,
                        }),
                    ));
                }
            }
            (StatusCode::OK, Err(_)) => {}
            (status, _) => outcomes.push((
                minted_urn(),
                entries::unavailable(
                    custodian,
                    "document",
                    &format!("its read was answered {status}"),
                ),
            )),
        }
    }
    let mut response = fhir_json(StatusCode::OK, &face::searchset(matches, outcomes));
    let accessed = accessed.map(|accessed| {
        let mut accessed = reads.into_iter().fold(accessed, Accessed::absorbing);
        accessed.operation = OPERATION;
        accessed
    });
    attach(&mut response, accessed);
    response
}

/// The answer to the read of the document at `url`, a URL relative to the
/// face's base the list named.
async fn document(admitted: &Admitted<'_>, arrived: Arrived<'_>, url: &str) -> Response {
    if let Some(token) = url.strip_prefix("Binary/") {
        return super::binary::resolved(admitted, arrived, token).await;
    }
    let query = url.strip_prefix("Patient/$summary?");
    match query.map(|query| SummaryRequest::from_query(Some(query))) {
        Some(Ok(summary)) => super::patient_summary::summary_of(admitted, arrived, &summary).await,
        // NOTE: the list writes every URL it names, so one of another form is no document.
        _ => super::outcome(
            StatusCode::NOT_FOUND,
            "not-found",
            "the list named a document at a URL the face does not read",
        ),
    }
}

/// The JSON body of `answer`, or why it reads as none.
async fn body(answer: Response) -> Result<Value, &'static str> {
    let bytes = axum::body::to_bytes(answer.into_body(), DOCUMENT_LIMIT)
        .await
        .map_err(|_unread| "the answer could not be read")?;
    serde_json::from_slice(&bytes).map_err(|_unread| "the answer is no JSON")
}

/// Reading a string member of a JSON value by its JSON pointer.
trait PointerStr {
    /// The string at `pointer`, when it holds one.
    fn pointer_str(&self, pointer: &str) -> Option<&str>;
}

impl PointerStr for Value {
    fn pointer_str(&self, pointer: &str) -> Option<&str> {
        pointer
            .split('/')
            .skip(1)
            .try_fold(self, |value, key| match key.parse::<usize>() {
                Ok(index) => value.as_array()?.get(index),
                Err(_) => value.get(key),
            })?
            .as_str()
    }
}
