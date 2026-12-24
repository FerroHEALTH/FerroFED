// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The audit trail the gateway reads back from its Audit Record Repository.
//!
//! A page of `GET {base}/operator/audit`, one record of
//! `GET {base}/operator/audit/{record_id}`, and every record of a range for
//! the export.
//!
//! A record reaches the console through the gateway's allow-list and is
//! read as the operator API's [`AuditRecord`], so a member the gateway might
//! add is dropped on the way in and no patient, `ehr_id` or token reaches
//! the page or the download (§5.4.1, N33). No specification governs the
//! read: our own design.

use ferrofed_operator_api::audit::{
    AuditEntry, AuditKind, AuditListRequest, AuditRecord, AuditTrail, MAX_RANGE_RECORDS,
    OutcomeFilter,
};
use ferrofed_operator_api::operator::MAX_PAGE;
use http::Method;
use openehr_its::rest::client::Request;

use crate::gateway::{AccessToken, Filtered, Gateway, GatewayError};

impl Filtered for AuditListRequest {
    type Answer = AuditTrail;
    const PATH: &str = "/operator/audit";
    fn pairs(&self) -> Vec<(&'static str, String)> {
        vec![
            ("offset", self.offset.to_string()),
            ("limit", self.limit.to_string()),
            ("from", self.from.clone().unwrap_or_default()),
            ("to", self.to.clone().unwrap_or_default()),
            ("kind", self.kind.map_or("", AuditKind::as_str).to_owned()),
            (
                "outcome",
                self.outcome.map_or("", OutcomeFilter::as_str).to_owned(),
            ),
            ("purpose", self.purpose.clone().unwrap_or_default()),
        ]
    }
}

/// The repository's id of one record, a FHIR `id` (FHIR R4 §2.24.0.1:
/// letters, digits, `-` and `.`, at most 64), so it is one path segment as
/// written and names no patient.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(transparent)]
pub struct AuditRecordId(String);

impl AuditRecordId {
    /// `text` as a record id, `None` for text that is not one.
    #[must_use]
    pub fn new(text: &str) -> Option<Self> {
        let legal = !text.is_empty()
            && text.len() <= 64
            && text
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.'));
        legal.then(|| Self(text.to_owned()))
    }
}

/// Every record of a range the export reads, or why it holds none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Walked {
    /// The records the range and the filter admit, newest first.
    Kept(Vec<AuditRecord>),
    /// The range holds more records than one read takes.
    TooMany,
    /// The gateway keeps no trail it can read back.
    NotKept,
}

impl Gateway {
    /// Reads the record `id` names (`GET {base}/operator/audit/{record_id}`).
    ///
    /// # Errors
    /// As [`Gateway::report`], a `404` among them for an id the repository
    /// does not hold and a `424` when the repository did not answer.
    pub async fn audit_record(
        &self,
        token: &AccessToken,
        id: &AuditRecordId,
    ) -> Result<AuditEntry, GatewayError> {
        let request = Request::new(Method::GET, format!("/operator/audit/{}", id.0));
        self.send(request, token).await
    }

    /// Reads every record `asked` admits, a page of [`MAX_PAGE`] at a time,
    /// up to the total the first page states and never more than
    /// [`MAX_RANGE_RECORDS`]; `asked`'s own page is ignored.
    ///
    /// # Errors
    /// As [`Gateway::report`], for the first page that fails.
    pub async fn audit_walk(
        &self,
        token: &AccessToken,
        asked: &AuditListRequest,
    ) -> Result<Walked, GatewayError> {
        let mut records = Vec::new();
        loop {
            let offset = u64::try_from(records.len()).unwrap_or(u64::MAX);
            let page = AuditListRequest {
                offset,
                limit: MAX_PAGE,
                ..asked.clone()
            };
            let page = match self.record(token, &page).await? {
                AuditTrail::Kept { page, .. } => page,
                AuditTrail::TooMany { .. } => return Ok(Walked::TooMany),
                AuditTrail::NotKept { .. } => return Ok(Walked::NotKept),
            };
            let read = page.items.len();
            records.extend(page.items);
            let held = u64::try_from(records.len()).unwrap_or(u64::MAX);
            // NOTE: no specification governs this: our own design; a trail that shrank
            // while it was read ends at its first empty page, and no walk passes the cap.
            if read == 0 || held >= page.total || held >= MAX_RANGE_RECORDS {
                return Ok(Walked::Kept(records));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::AuditRecordId;

    #[test]
    fn a_record_id_is_a_fhir_id() {
        assert!(AuditRecordId::new("AR-5591.0213").is_some());
        assert!(AuditRecordId::new("").is_none());
        assert!(AuditRecordId::new("a/b").is_none());
        assert!(AuditRecordId::new("a b").is_none());
        assert!(AuditRecordId::new(&"a".repeat(65)).is_none());
    }
}
