// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Audit trail page's props: a page of the trail, one record's sheet,
//! and the document the export downloads.
//!
//! Every record is read from the gateway's read-back of its Audit Record
//! Repository, which lets out only its allow-list: codes, the outcome, the
//! purposes of use, the client and the roles of who asked, the gateway's
//! request id and, for an operator action, the operator and the route. A
//! view names what its screen shows of that and no more, so no patient,
//! `ehr_id` or token reaches the browser (§5.4.1, N33). No specification
//! governs these views: our own design.

use std::collections::BTreeMap;

use ferrofed_operator_api::audit::{
    AuditCoding, AuditDestination, AuditEntry, AuditKind, AuditOutcome, AuditRecord, AuditRevision,
    AuditTrail, OutcomeFilter,
};
use serde::Serialize;

/// The words a coding is shown in: its display, else its code.
fn shown(coding: &AuditCoding) -> String {
    coding
        .display
        .clone()
        .unwrap_or_else(|| coding.code.clone())
}

/// One purpose of use as a facet offers it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Purpose {
    /// The code the `purpose` filter takes.
    pub code: String,
    /// The words it is shown in.
    pub label: String,
}

/// One record as the trail lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrailRow {
    /// The repository's id of the record.
    pub id: String,
    /// When it was recorded, RFC 3339.
    pub recorded: String,
    /// An access or an operator action.
    pub kind: AuditKind,
    /// What happened: the event's last subtype, else its type, in words.
    pub event: String,
    /// The code of what happened: the last subtype's, else the type's.
    pub event_code: String,
    /// The method and route of an operator action.
    pub operation: Option<String>,
    /// The configuration revision event an operator action made.
    pub revision: Option<AuditRevision>,
    /// Who acted: the operator's subject, else the client.
    pub actor: Option<String>,
    /// The purposes of use, in words.
    pub purposes: Vec<String>,
    /// How it ended.
    pub outcome: AuditOutcome,
    /// What the gateway wrote of the outcome.
    pub outcome_description: Option<String>,
    /// Whether it was an emergency access.
    pub emergency: bool,
    /// The member nodes an access reached, by node id.
    pub nodes: Vec<String>,
}

impl From<&AuditRecord> for TrailRow {
    fn from(record: &AuditRecord) -> Self {
        Self {
            id: record.id.clone(),
            recorded: record.recorded.clone(),
            kind: record.kind,
            event: record
                .subtypes
                .last()
                .map_or_else(|| shown(&record.event), shown),
            event_code: record
                .subtypes
                .last()
                .map_or_else(|| record.event.code.clone(), |coding| coding.code.clone()),
            operation: record.operation.clone(),
            revision: record.revision.clone(),
            actor: record
                .operator
                .as_ref()
                .map(|operator| operator.subject.clone())
                .or_else(|| record.client.clone()),
            purposes: record.purposes.iter().map(shown).collect(),
            outcome: record.outcome,
            outcome_description: record.outcome_description.clone(),
            emergency: record.emergency,
            nodes: record
                .origins
                .iter()
                .map(|origin| origin.node.clone())
                .collect(),
        }
    }
}

/// The trail as the page draws it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "state",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum Trail {
    /// A page of the records the range and the filters admit.
    Kept {
        /// The page's rows, newest first.
        rows: Vec<TrailRow>,
        /// How many records the range and the filters admit.
        total: u64,
        /// The purposes of use the page's records declare, for the facet.
        purposes: Vec<Purpose>,
    },
    /// The range holds more records than one read takes.
    TooMany {
        /// The most records one read takes.
        limit: u64,
    },
    /// The gateway keeps no trail it can read back.
    NotKept {
        /// Where it sends its records instead.
        destination: AuditDestination,
    },
}

impl From<AuditTrail> for Trail {
    fn from(trail: AuditTrail) -> Self {
        match trail {
            AuditTrail::Kept { page } => {
                let purposes: BTreeMap<String, String> = page
                    .items
                    .iter()
                    .flat_map(|record| &record.purposes)
                    .map(|coding| (coding.code.clone(), shown(coding)))
                    .collect();
                Self::Kept {
                    rows: page.items.iter().map(TrailRow::from).collect(),
                    total: page.total,
                    purposes: purposes
                        .into_iter()
                        .map(|(code, label)| Purpose { code, label })
                        .collect(),
                }
            }
            AuditTrail::TooMany { limit } => Self::TooMany { limit },
            AuditTrail::NotKept { destination } => Self::NotKept { destination },
        }
    }
}

/// One record as its sheet shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordView {
    /// The row the trail lists it as.
    #[serde(flatten)]
    pub row: TrailRow,
    /// The event's type, in words.
    pub event_type: String,
    /// The action code: `C`, `R`, `U`, `D` or `E`.
    pub action: Option<String>,
    /// The client the caller used.
    pub client: Option<String>,
    /// The roles the user who asked acted in, in words.
    pub roles: Vec<String>,
    /// The organisation the user acted for.
    pub organisation: Option<String>,
    /// The operator's issuer, for an operator action.
    pub issuer: Option<String>,
    /// The gateway's request id, which the query record shares.
    pub request_id: Option<String>,
    /// The stored query the access ran, by name and version.
    pub stored_query: Option<String>,
    /// How many result rows the access delivered.
    pub delivered: Option<u64>,
    /// The site of the recording system.
    pub site: Option<String>,
    /// The record as the gateway let it out, as JSON for the Copy button.
    pub json: String,
}

impl From<AuditRecord> for RecordView {
    #[expect(
        clippy::expect_used,
        reason = "a record of strings, numbers and string-keyed members always writes as JSON"
    )]
    fn from(record: AuditRecord) -> Self {
        let json = serde_json::to_string_pretty(&record)
            .expect("an audit record should always write as JSON");
        Self {
            row: TrailRow::from(&record),
            event_type: shown(&record.event),
            action: record.action,
            client: record.client,
            roles: record.roles.iter().map(shown).collect(),
            organisation: record.organisation,
            issuer: record.operator.and_then(|operator| operator.issuer),
            request_id: record.request_id,
            stored_query: record.stored_query,
            delivered: record.delivered,
            site: record.site,
            json,
        }
    }
}

/// One record's sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum Sheet {
    /// The record.
    Kept {
        /// The record.
        record: Box<RecordView>,
    },
    /// The gateway keeps no trail it can read back.
    NotKept {
        /// Where it sends its records instead.
        destination: AuditDestination,
    },
}

impl From<AuditEntry> for Sheet {
    fn from(entry: AuditEntry) -> Self {
        match entry {
            AuditEntry::Kept { record } => Self::Kept {
                record: Box::new(RecordView::from(*record)),
            },
            AuditEntry::NotKept { destination } => Self::NotKept { destination },
        }
    }
}

/// The range and the filters an export was read with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Exported {
    /// The start of the range, RFC 3339, inclusive; absent for the gateway's
    /// last 24 hours.
    pub from: Option<String>,
    /// The end of the range, RFC 3339, exclusive.
    pub to: Option<String>,
    /// The kind the export kept.
    pub kind: Option<AuditKind>,
    /// The outcomes the export kept.
    pub outcome: Option<OutcomeFilter>,
    /// The purpose of use the export kept, by its code.
    pub purpose: Option<String>,
}

/// The document `GET /audit/export` downloads: the filter and every record
/// it admits, each as the gateway's allow-list let it out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Export {
    /// The range and the filters.
    pub filter: Exported,
    /// How many records the document holds.
    pub count: usize,
    /// The records, newest first.
    pub records: Vec<AuditRecord>,
}

#[cfg(test)]
mod tests {
    use ferrofed_operator_api::audit::{AuditCoding, AuditKind, AuditOutcome, AuditRecord};

    use super::TrailRow;

    fn coding(code: &str, display: Option<&str>) -> AuditCoding {
        AuditCoding {
            system: None,
            code: code.to_owned(),
            display: display.map(str::to_owned),
        }
    }

    #[test]
    fn a_row_names_the_last_subtype_and_the_operator_before_the_client() {
        let record = AuditRecord {
            id: "rec-1".to_owned(),
            recorded: "2026-12-20T10:00:00Z".to_owned(),
            kind: AuditKind::Operator,
            event: coding("rest", Some("RESTful Operation")),
            subtypes: vec![coding("update", None), coding("probe", Some("Probe now"))],
            action: Some("E".to_owned()),
            outcome: AuditOutcome::Success,
            outcome_description: None,
            purposes: vec![coding("HOPERAT", None)],
            client: Some("ferrofed-console".to_owned()),
            roles: Vec::new(),
            organisation: None,
            emergency: false,
            request_id: None,
            stored_query: None,
            delivered: None,
            origins: Vec::new(),
            operator: Some(ferrofed_operator_api::audit::AuditOperator {
                issuer: None,
                subject: "operator-sam".to_owned(),
            }),
            operation: Some("POST /admin/nodes/{node}/probe".to_owned()),
            revision: None,
            site: None,
        };
        let row = TrailRow::from(&record);
        assert_eq!(row.event, "Probe now");
        assert_eq!(row.actor.as_deref(), Some("operator-sam"));
        assert_eq!(row.purposes, ["HOPERAT"]);
    }
}
