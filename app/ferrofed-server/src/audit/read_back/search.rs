// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The ITI-81 search the read-back and the operator's audit trail send, and
//! the read of one record the trail sends.
//!
//! It is `GET [base]/AuditEvent` with a `date` range (IHE `RESTful` ATNA
//! §3.81.4.1.2.1). Each page of the `searchset` Bundle the repository
//! answers is read (§3.81.4.2.2), and the `next` link is followed (FHIR R4
//! Search §3.1.1.6) while it stays at the repository's own origin. One record is read
//! as `GET [base]/AuditEvent/[id]` (FHIR R4 `RESTful` API §3.1.0.1.1).

use std::collections::BTreeMap;
use std::ops::ControlFlow;

use ferrohealth_smart::client::outbound::{OutboundClient, SendError};
use fhir_types::codec::{Json as _, Object, Path, Value};
use fhir_types::r4::audit_event::AuditEvent;
use fhir_types::r4::bundle::Bundle;
use fhir_types::r4::resource::Resource;
use http::header::ACCEPT;
use http::{Method, StatusCode};
use jiff::Timestamp;
use url::Url;

use super::record::{Mark, Written};

/// The media type the search asks for.
const FHIR_JSON: &str = "application/fhir+json";

/// The page size the search asks for (FHIR R4 Search §3.1.1.5.6).
// NOTE: no specification governs this: our own design; a repository may answer fewer.
const PAGE: &str = "100";

/// The most pages one search reads.
// NOTE: no specification governs this: our own design; a window the read-back sends is at
// most a day of one gateway's records, which a hundred thousand records cover.
const PAGES: usize = 1000;

/// Why a search of the repository failed.
#[derive(Debug, thiserror::Error)]
pub enum SearchError {
    /// The repository could not be reached, or no credential for it could
    /// be obtained.
    #[error("the audit repository could not be searched")]
    Unreached(#[source] Box<dyn std::error::Error + Send + Sync>),
    /// The repository answered the search with another status than `200`.
    #[error("the audit repository refused the search with {status}")]
    Refused {
        /// The status it answered.
        status: StatusCode,
    },
    /// An answer is no FHIR R4 `Bundle`.
    #[error("the audit repository answered the search with no FHIR R4 Bundle")]
    Unreadable(#[source] Box<dyn std::error::Error + Send + Sync>),
    /// A `next` link leads away from the repository.
    #[error("the audit repository's next page is at another origin")]
    ForeignPage,
    /// The answer runs past the most pages one search reads.
    #[error("the audit repository's answer runs past {PAGES} pages")]
    TooLong,
}

impl SearchError {
    /// The class the health report names this failure by.
    pub(crate) fn class(&self) -> &'static str {
        match self {
            Self::Unreached(_) => "read-back-unreached",
            Self::Refused { .. } => "read-back-refused",
            Self::Unreadable(_) | Self::ForeignPage | Self::TooLong => "read-back-unreadable",
        }
    }
}

/// The access records the repository at `base` holds recorded in
/// `[from, to)`, as their marks by request id.
///
/// # Errors
///
/// A [`SearchError`] for a repository that cannot be reached, refuses the
/// search or answers with what does not read.
pub(crate) async fn held(
    client: &OutboundClient,
    base: &Url,
    from: Timestamp,
    to: Timestamp,
) -> Result<BTreeMap<String, Vec<Mark>>, SearchError> {
    let mut held: BTreeMap<String, Vec<Mark>> = BTreeMap::new();
    each(client, base, (from, to, &[]), |event| {
        if let Some(written) = Written::of_event(&event) {
            held.entry(written.request).or_default().push(written.mark);
        }
        ControlFlow::Continue(())
    })
    .await?;
    Ok(held)
}

/// Hands `visit` each `AuditEvent` the repository at `base` holds recorded
/// in `[from, to)` that the search parameters `more` match, page by page,
/// until the answer ends or `visit` breaks.
///
/// # Errors
///
/// A [`SearchError`] for a repository that cannot be reached, refuses the
/// search or answers with what does not read.
pub(crate) async fn each(
    client: &OutboundClient,
    base: &Url,
    (from, to, more): (Timestamp, Timestamp, &[(&str, &str)]),
    mut visit: impl FnMut(AuditEvent) -> ControlFlow<()>,
) -> Result<(), SearchError> {
    let mut url = base
        .join("AuditEvent")
        .map_err(|error| SearchError::Unreached(Box::new(error)))?;
    url.query_pairs_mut()
        .append_pair("date", &format!("ge{from}"))
        .append_pair("date", &format!("lt{to}"))
        .extend_pairs(more)
        .append_pair("_count", PAGE);
    for _ in 0..PAGES {
        let mut bundle = page(client, &url).await?;
        for entry in std::mem::take(&mut bundle.entry) {
            if let Some(Resource::AuditEvent(event)) = entry.resource
                && visit(*event).is_break()
            {
                return Ok(());
            }
        }
        let next = bundle
            .link
            .iter()
            .find(|link| link.relation.value.as_deref() == Some("next"))
            .and_then(|link| link.url.value.as_deref());
        let Some(next) = next else {
            return Ok(());
        };
        let next = Url::parse(next).map_err(|error| SearchError::Unreadable(Box::new(error)))?;
        if next.origin() != base.origin() {
            return Err(SearchError::ForeignPage);
        }
        url = next;
    }
    Err(SearchError::TooLong)
}

/// The page at `url`.
async fn page(client: &OutboundClient, url: &Url) -> Result<Bundle, SearchError> {
    let object = object(client, url)
        .await?
        .map_err(|status| SearchError::Refused { status })?;
    Bundle::from_json(&object, &mut Path::lenient("Bundle"))
        .map_err(|error| SearchError::Unreadable(Box::new(error)))
}

/// The `AuditEvent` the repository at `base` holds as `id`, a FHIR R4 read
/// (`GET [base]/AuditEvent/[id]`, FHIR R4 `RESTful` API §3.1.0.1.1), or
/// `None` when it holds none: it answers `404` or `410`.
///
/// # Errors
///
/// A [`SearchError`] for a repository that cannot be reached, refuses the
/// read or answers with what does not read.
pub(crate) async fn read(
    client: &OutboundClient,
    base: &Url,
    id: &str,
) -> Result<Option<AuditEvent>, SearchError> {
    let url = base
        .join("AuditEvent/")
        .and_then(|events| events.join(id))
        .map_err(|error| SearchError::Unreached(Box::new(error)))?;
    let Ok(object) = object(client, &url).await? else {
        return Ok(None);
    };
    AuditEvent::from_json(&object, &mut Path::lenient("AuditEvent"))
        .map(Some)
        .map_err(|error| SearchError::Unreadable(Box::new(error)))
}

/// The JSON object the repository answers `GET url` with, or the status of
/// a `404` or a `410`, which say it holds nothing there.
async fn object(
    client: &OutboundClient,
    url: &Url,
) -> Result<Result<Object, StatusCode>, SearchError> {
    let answer = client
        .send(&Method::GET, url, |request| {
            request.header(ACCEPT, FHIR_JSON)
        })
        .await
        .map_err(|error| match error {
            SendError::Transport(error) => SearchError::Unreached(Box::new(error.without_url())),
            other => SearchError::Unreached(Box::new(other)),
        })?;
    let status = answer.status();
    if status == StatusCode::NOT_FOUND || status == StatusCode::GONE {
        return Ok(Err(status));
    }
    if status != StatusCode::OK {
        return Err(SearchError::Refused { status });
    }
    let body = answer
        .bytes()
        .await
        .map_err(|error| SearchError::Unreached(Box::new(error.without_url())))?;
    let value: Value =
        serde_json::from_slice(&body).map_err(|error| SearchError::Unreadable(Box::new(error)))?;
    let Value::Object(object) = value else {
        return Err(SearchError::Unreadable(
            "the answer is no JSON object".into(),
        ));
    };
    Ok(Ok(object))
}
