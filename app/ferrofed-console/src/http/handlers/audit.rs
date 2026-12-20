// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Audit trail page, `GET /audit`, and its export,
//! `GET /audit/export`.
//!
//! The trail is read back through the gateway from its Audit Record
//! Repository (`GET {base}/operator/audit`), a page at a time, by a range of
//! days and the filters the address carries; `?record=<id>` opens one
//! record's sheet, read on the server so the sheet survives a reload. The
//! export walks the gateway's pages for the same range and filters, at most
//! [`MAX_RANGE_RECORDS`](ferrofed_operator_api::audit::MAX_RANGE_RECORDS),
//! into one JSON download. The address names no patient (§5.4.1, N33). No
//! specification governs the console: our own design.

use ferrofed_operator_api::audit::{AuditKind, AuditListRequest, OutcomeFilter};
use jiff::civil::Date;
use jiff::tz::TimeZone;
use laravel::http::Download;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Serialize;

use crate::config::Site;
use crate::gateway::audit::{AuditRecordId, Walked};
use crate::gateway::{Failure, FailureKind, Gateway};
use crate::http::handlers::queries::given;
use crate::http::middleware::handle_inertia_requests::ACTION_FAILURE;
use crate::preferences::Preferences;
use crate::views::audit::{Export, Exported, Sheet, Trail};
use crate::views::operator::Signed;
use crate::views::overview::Part;

/// The rows a page of the trail holds.
const PAGE: u64 = 25;

/// The trail's range and filters, from the address.
#[laravel::query]
#[derive(Debug)]
pub struct AuditQuery {
    /// The first day of the range, `YYYY-MM-DD`, included.
    pub from: Option<String>,
    /// The last day of the range, `YYYY-MM-DD`, included.
    pub to: Option<String>,
    /// One kind: `access` or `operator`.
    pub kind: Option<String>,
    /// One outcome: `success` or `failure`.
    pub outcome: Option<String>,
    /// One purpose of use, by its code.
    pub purpose: Option<String>,
    /// The page, from 1.
    #[default = 1]
    pub page: u64,
    /// The record whose sheet is open.
    pub record: Option<String>,
}

/// The range and filters the page draws back into its controls.
#[derive(Debug, Clone, Serialize)]
struct Filters {
    #[serde(serialize_with = "iso_day")]
    from: Option<Date>,
    #[serde(serialize_with = "iso_day")]
    to: Option<Date>,
    kind: Option<AuditKind>,
    outcome: Option<OutcomeFilter>,
    purpose: Option<String>,
    page: u64,
}

/// A day as the page's range picker takes it, `YYYY-MM-DD`.
#[expect(
    clippy::ref_option,
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's serialize_with hands the field over by reference"
)]
fn iso_day<S: serde::Serializer>(day: &Option<Date>, serializer: S) -> Result<S::Ok, S::Error> {
    match day {
        Some(day) => serializer.collect_str(day),
        None => serializer.serialize_none(),
    }
}

impl Filters {
    /// The filters `query` names.
    ///
    /// # Errors
    /// Fails with `422` for a day that is no ISO day, a range that ends
    /// before it starts, and a kind or an outcome the trail does not know.
    fn of(query: AuditQuery) -> laravel::Result<(Self, Option<String>)> {
        let day = |text: Option<String>| -> laravel::Result<Option<Date>> {
            given(text)
                .map(|text| text.parse::<Date>().ok().or_abort(422))
                .transpose()
        };
        let (from, to) = match (day(query.from)?, day(query.to)?) {
            (Some(from), Some(to)) => (Some(from), Some(to)),
            (Some(day), None) | (None, Some(day)) => (Some(day), Some(day)),
            (None, None) => (None, None),
        };
        laravel::abort_if(from > to, 422)?;
        let kind = match given(query.kind) {
            None => None,
            Some(text) => Some(
                AuditKind::ALL
                    .into_iter()
                    .find(|kind| kind.as_str() == text)
                    .or_abort(422)?,
            ),
        };
        let outcome = match given(query.outcome) {
            None => None,
            Some(text) => Some(
                OutcomeFilter::ALL
                    .into_iter()
                    .find(|outcome| outcome.as_str() == text)
                    .or_abort(422)?,
            ),
        };
        let filters = Self {
            from,
            to,
            kind,
            outcome,
            purpose: given(query.purpose),
            page: query.page.max(1),
        };
        Ok((filters, given(query.record)))
    }

    /// The gateway's request for the page the filters name, the days read
    /// as whole days in `zone`.
    ///
    /// # Errors
    /// Fails with `422` for a day `zone` cannot place.
    fn asked(&self, zone: &TimeZone) -> laravel::Result<AuditListRequest> {
        let instant = |day: Date| -> laravel::Result<String> {
            Ok(day
                .to_zoned_datetime(zone.clone())
                .ok()
                .or_abort(422)?
                .timestamp()
                .to_string())
        };
        let from = self.from.map(instant).transpose()?;
        let to = self
            .to
            .map(|day| day.tomorrow().ok().or_abort(422).and_then(instant))
            .transpose()?;
        Ok(AuditListRequest {
            from,
            to,
            offset: self.page.saturating_sub(1).saturating_mul(PAGE),
            limit: PAGE,
            kind: self.kind,
            outcome: self.outcome,
            purpose: self.purpose.clone(),
        })
    }

    /// The address of the page these filters name, its page dropped.
    fn address(&self) -> String {
        let mut pairs = url::form_urlencoded::Serializer::new(String::new());
        if let (Some(from), Some(to)) = (self.from, self.to) {
            pairs.append_pair("from", &from.to_string());
            pairs.append_pair("to", &to.to_string());
        }
        if let Some(kind) = self.kind {
            pairs.append_pair("kind", kind.as_str());
        }
        if let Some(outcome) = self.outcome {
            pairs.append_pair("outcome", outcome.as_str());
        }
        if let Some(purpose) = &self.purpose {
            pairs.append_pair("purpose", purpose);
        }
        let query = pairs.finish();
        if query.is_empty() {
            "/audit".to_owned()
        } else {
            format!("/audit?{query}")
        }
    }
}

/// The time zone the operator reads days in: their own choice, else the
/// site's.
fn zone(request: &Request, site: &Site) -> TimeZone {
    let name = Preferences::of(request)
        .time_zone
        .map_or_else(|| site.time_zone.clone(), String::from);
    // NOTE: no specification governs this: our own design; both names are held to the
    // bundled IANA database when they are read, so a miss is never met and reads as UTC.
    TimeZone::get(&name).unwrap_or(TimeZone::UTC)
}

/// `GET /audit`: one page of the trail, newest first, and the sheet of the
/// record the address names.
///
/// # Errors
/// Fails with `422` for a range or a filter the trail does not take.
pub async fn index(
    gateway: Inject<Gateway>,
    site: Inject<Site>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Page> {
    let action = request
        .session()
        .ok()
        .and_then(|session| session.pull::<Failure>(ACTION_FAILURE));
    let zone = zone(&request, &site);
    let (filters, record) = Filters::of(request.query().await?)?;
    let asked = filters.asked(&zone)?;
    let record = record.map(|text| AuditRecordId::new(&text));
    let (trail, sheet) = tokio::join!(gateway.record(&token, &asked), async {
        match &record {
            Some(Some(id)) => Some(gateway.audit_record(&token, id).await),
            _ => None,
        }
    });
    let trail = Part::of("audit trail", trail, Trail::from);
    let sheet = sheet.map(|read| Part::of("audit record", read, Sheet::from));
    // NOTE: no specification governs this: our own design; an id that is no FHIR id is
    // one no repository holds, so its sheet opens as not found.
    let sheet = match record {
        Some(None) => Some(Part::Failed {
            failure: Failure {
                kind: FailureKind::Refused,
                status: Some(404),
                code: None,
            },
        }),
        _ => sheet,
    };
    Ok(inertia::render(
        "Audit/Index",
        props! { trail => trail, record => sheet, filters => filters, action => action },
    ))
}

/// `GET /audit/export`: the records the range and the filters admit as
/// one JSON download.
///
/// It reads at most
/// [`MAX_RANGE_RECORDS`](ferrofed_operator_api::audit::MAX_RANGE_RECORDS).
/// A read that fails, or a range the gateway cannot read whole, returns to
/// the page, which says why.
///
/// # Errors
/// Fails with `422` for a range or a filter the trail does not take.
///
/// # Panics
/// Never: a document of strings, numbers and string-keyed members always
/// writes as JSON.
pub async fn export(
    gateway: Inject<Gateway>,
    site: Inject<Site>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Response> {
    let zone = zone(&request, &site);
    let (filters, _) = Filters::of(request.query().await?)?;
    let asked = filters.asked(&zone)?;
    let back = Redirect::to(filters.address());
    let records = match gateway.audit_walk(&token, &asked).await {
        Ok(Walked::Kept(records)) => records,
        Ok(Walked::TooMany | Walked::NotKept) => return Ok(back.into_response()),
        Err(error) => {
            let failure = error.failure();
            tracing::warn!(action = "export audit trail", kind = ?failure.kind, status = ?failure.status, "an action on the gateway failed");
            return Ok(back.with(ACTION_FAILURE, failure).into_response());
        }
    };
    let document = Export {
        filter: Exported {
            from: asked.from,
            to: asked.to,
            kind: asked.kind,
            outcome: asked.outcome,
            purpose: asked.purpose,
        },
        count: records.len(),
        records,
    };
    #[expect(
        clippy::expect_used,
        reason = "a document of strings, numbers and string-keyed members always writes as JSON"
    )]
    let body =
        serde_json::to_vec_pretty(&document).expect("the export should always write as JSON");
    Ok(Download::new("audit-trail.json", body).into_response())
}
