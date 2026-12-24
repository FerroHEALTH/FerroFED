// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The audit trail as the operator surface reads it back from the Audit
//! Record Repository: `GET {base}/operator/audit` and
//! `GET {base}/operator/audit/{record_id}`.
//!
//! The repository is the one record of every access the gateway
//! intermediated (Regulation (EU) 2025/327 Annex II 3.2) and every write
//! action an operator ran on the admin listener; the gateway keeps no copy.
//! A record leaves the gateway through an allow-list: its codes, its
//! outcome, its purposes of use, the client and the roles of the user who
//! asked, the gateway's own request id and, for an operator action, the
//! operator and the route. It never carries the data subject, the query, the
//! data accessed, an `ehr_id` or the identifier or name of the person who
//! asked (§5.4.1, N33). No specification governs the read: our own design.

use serde::{Deserialize, Serialize};

use crate::operator::{Page, PageRequest};

/// The most records of one range a read of the trail takes.
// NOTE: no specification governs this: our own design; ITI-81 fixes no order, so a read
// sorts the whole range, and a range of more asks for a narrower one.
pub const MAX_RANGE_RECORDS: u64 = 10_000;

/// What a record of the trail records.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AuditKind {
    /// An access the gateway intermediated.
    Access,
    /// A write action an operator ran on the admin listener.
    Operator,
}

impl AuditKind {
    /// Every kind, in the order a filter lists them.
    pub const ALL: [Self; 2] = [Self::Access, Self::Operator];

    /// The kind as the wire spells it, the value the `kind` filter takes.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Access => "access",
            Self::Operator => "operator",
        }
    }
}

/// How the recorded event ended, as FHIR R4 `audit-event-outcome` codes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AuditOutcome {
    /// `0`: the action completed.
    Success,
    /// `4`: the action failed for a cause the request carried.
    MinorFailure,
    /// `8`: the action failed on an unexpected error.
    SeriousFailure,
    /// `12`: the recording system became unavailable.
    MajorFailure,
}

impl AuditOutcome {
    /// The outcome the FHIR R4 `audit-event-outcome` `code` names, or `None`
    /// for a code the value set does not hold.
    #[must_use]
    pub fn of_code(code: &str) -> Option<Self> {
        match code {
            "0" => Some(Self::Success),
            "4" => Some(Self::MinorFailure),
            "8" => Some(Self::SeriousFailure),
            "12" => Some(Self::MajorFailure),
            _ => None,
        }
    }
}

/// Which outcomes a listing admits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OutcomeFilter {
    /// Only records whose outcome is success.
    Success,
    /// Only records whose outcome is any failure.
    Failure,
}

impl OutcomeFilter {
    /// Every filter, in the order a facet lists them.
    pub const ALL: [Self; 2] = [Self::Success, Self::Failure];

    /// The filter as the wire spells it, the value the `outcome` filter
    /// takes.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Failure => "failure",
        }
    }

    /// Whether `outcome` passes the filter.
    #[must_use]
    pub fn admits(self, outcome: AuditOutcome) -> bool {
        (outcome == AuditOutcome::Success) == (self == Self::Success)
    }
}

/// A code as the record writes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditCoding {
    /// The code system, when the record names one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    /// The code.
    pub code: String,
    /// How the record displays it, when it does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
}

/// The operator who ran an action, as the token the gate verified named
/// them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditOperator {
    /// The token's issuer, absent for the development loopback operator.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issuer: Option<String>,
    /// The token's subject.
    pub subject: String,
}

/// One member node an access reached, as its record names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditOrigin {
    /// The member's node id.
    pub node: String,
    /// How the member answered, when the record says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
}

/// One record of the trail, as the operator surface lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditRecord {
    /// The repository's id of the record.
    pub id: String,
    /// When the event was recorded, RFC 3339.
    pub recorded: String,
    /// Whether it records an access or an operator action.
    pub kind: AuditKind,
    /// The event's type.
    pub event: AuditCoding,
    /// The event's subtypes, in order.
    pub subtypes: Vec<AuditCoding>,
    /// The action code: `C`, `R`, `U`, `D` or `E`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    /// How it ended.
    pub outcome: AuditOutcome,
    /// What the gateway wrote of the outcome, when it wrote anything.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome_description: Option<String>,
    /// The purposes of use the caller declared.
    pub purposes: Vec<AuditCoding>,
    /// The client application the caller used (`client_id`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client: Option<String>,
    /// The roles the user who asked acted in, such as `person` or `client`.
    pub roles: Vec<AuditCoding>,
    /// The name of the organisation the user acted for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub organisation: Option<String>,
    /// Whether the access was an emergency access (Regulation (EU) 2025/327
    /// Art 11(5)).
    pub emergency: bool,
    /// The gateway's own request id, which a query record shares.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    /// The stored query the access ran, by its qualified name and version.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stored_query: Option<String>,
    /// How many result rows the access delivered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivered: Option<u64>,
    /// The member nodes the access reached.
    pub origins: Vec<AuditOrigin>,
    /// The operator who ran an operator action.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operator: Option<AuditOperator>,
    /// The method and route template of an operator action.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operation: Option<String>,
    /// The configuration revision event an operator action made, such as
    /// `revision-approved`, with the revision it names.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<AuditRevision>,
    /// The site of the recording system, when the record names one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub site: Option<String>,
}

/// A configuration revision event an operator action made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditRevision {
    /// The event, such as `revision-approved`.
    pub event: String,
    /// The revision's id.
    pub id: String,
}

/// Where the gateway sends its audit records, when it keeps no trail the
/// operator surface can read back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AuditDestination {
    /// To the `ferrofed::audit` log target, which the gateway cannot read.
    Log,
    /// Nowhere, which only a development profile admits.
    Off,
}

/// The answer of `GET {base}/operator/audit`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum AuditTrail {
    /// The page of the records the range and the filter admit, newest
    /// first, with how many there are.
    Kept {
        /// The page.
        page: Page<AuditRecord>,
        /// Every purpose of use the records of the range declare, each code
        /// once and in its order, whatever the filter.
        purposes: Vec<AuditCoding>,
    },
    /// The range holds more of the gateway's records than one read takes,
    /// [`MAX_RANGE_RECORDS`].
    TooMany {
        /// The most records one read takes.
        limit: u64,
    },
    /// The gateway sends its records to no repository it can read.
    NotKept {
        /// Where it sends them.
        destination: AuditDestination,
    },
}

/// The answer of `GET {base}/operator/audit/{record_id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum AuditEntry {
    /// The record.
    Kept {
        /// The record.
        record: Box<AuditRecord>,
    },
    /// The gateway sends its records to no repository it can read.
    NotKept {
        /// Where it sends them.
        destination: AuditDestination,
    },
}

/// The query string of `GET {base}/operator/audit`: the range, a page and a
/// filter.
// NOTE: no specification governs this: our own design; the members are flat, as the
// other listings' are, because a flattened page would read its numbers as text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AuditListRequest {
    /// The start of the range, RFC 3339, inclusive; 24 hours before `to`
    /// when absent.
    pub from: Option<String>,
    /// The end of the range, RFC 3339, exclusive; now when absent.
    pub to: Option<String>,
    /// How many records to skip.
    pub offset: u64,
    /// How many records to answer, at most [`MAX_PAGE`](crate::operator::MAX_PAGE).
    pub limit: u64,
    /// Only records of this kind.
    pub kind: Option<AuditKind>,
    /// Only records of these outcomes.
    pub outcome: Option<OutcomeFilter>,
    /// Only records that declare this purpose of use, by its code.
    pub purpose: Option<String>,
}

impl Default for AuditListRequest {
    fn default() -> Self {
        let page = PageRequest::default();
        Self {
            from: None,
            to: None,
            offset: page.offset,
            limit: page.limit,
            kind: None,
            outcome: None,
            purpose: None,
        }
    }
}

impl AuditListRequest {
    /// The page the request asks for.
    #[must_use]
    pub const fn page(&self) -> PageRequest {
        PageRequest {
            offset: self.offset,
            limit: self.limit,
        }
    }

    /// Whether `record` passes the request's filter.
    #[must_use]
    pub fn admits(&self, record: &AuditRecord) -> bool {
        self.kind.is_none_or(|kind| record.kind == kind)
            && self
                .outcome
                .is_none_or(|filter| filter.admits(record.outcome))
            && self
                .purpose
                .as_deref()
                .is_none_or(|purpose| record.purposes.iter().any(|coding| coding.code == purpose))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AuditCoding, AuditDestination, AuditKind, AuditListRequest, AuditOutcome, AuditRecord,
        AuditTrail, OutcomeFilter,
    };

    fn record(kind: AuditKind, outcome: AuditOutcome, purpose: &str) -> AuditRecord {
        AuditRecord {
            id: "rec-1".to_owned(),
            recorded: "2026-12-20T10:00:00Z".to_owned(),
            kind,
            event: AuditCoding {
                system: None,
                code: "rest".to_owned(),
                display: None,
            },
            subtypes: Vec::new(),
            action: Some("E".to_owned()),
            outcome,
            outcome_description: None,
            purposes: vec![AuditCoding {
                system: None,
                code: purpose.to_owned(),
                display: None,
            }],
            client: None,
            roles: Vec::new(),
            organisation: None,
            emergency: false,
            request_id: None,
            stored_query: None,
            delivered: None,
            origins: Vec::new(),
            operator: None,
            operation: None,
            revision: None,
            site: None,
        }
    }

    #[test]
    fn the_filter_admits_by_kind_outcome_and_purpose() {
        let request = AuditListRequest {
            kind: Some(AuditKind::Access),
            outcome: Some(OutcomeFilter::Failure),
            purpose: Some("ETREAT".to_owned()),
            ..AuditListRequest::default()
        };
        assert!(request.admits(&record(
            AuditKind::Access,
            AuditOutcome::MinorFailure,
            "ETREAT"
        )));
        assert!(!request.admits(&record(
            AuditKind::Operator,
            AuditOutcome::MinorFailure,
            "ETREAT"
        )));
        assert!(!request.admits(&record(AuditKind::Access, AuditOutcome::Success, "ETREAT")));
        assert!(!request.admits(&record(
            AuditKind::Access,
            AuditOutcome::SeriousFailure,
            "TREAT"
        )));
    }

    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "a test asserts, and returns its setup errors"
    )]
    fn a_trail_not_kept_names_its_destination() -> Result<(), serde_json::Error> {
        let written = serde_json::to_string(&AuditTrail::NotKept {
            destination: AuditDestination::Log,
        })?;
        assert_eq!(written, r#"{"state":"not-kept","destination":"log"}"#);
        Ok(())
    }

    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "a test asserts, and returns its setup errors"
    )]
    fn each_filter_value_is_spelled_as_the_wire_spells_it() -> Result<(), serde_json::Error> {
        for kind in AuditKind::ALL {
            assert_eq!(serde_json::to_value(kind)?, kind.as_str());
        }
        for filter in OutcomeFilter::ALL {
            assert_eq!(serde_json::to_value(filter)?, filter.as_str());
        }
        Ok(())
    }

    #[test]
    fn every_outcome_code_reads() {
        assert_eq!(AuditOutcome::of_code("0"), Some(AuditOutcome::Success));
        assert_eq!(AuditOutcome::of_code("4"), Some(AuditOutcome::MinorFailure));
        assert_eq!(
            AuditOutcome::of_code("8"),
            Some(AuditOutcome::SeriousFailure)
        );
        assert_eq!(
            AuditOutcome::of_code("12"),
            Some(AuditOutcome::MajorFailure)
        );
        assert_eq!(AuditOutcome::of_code("1"), None);
    }
}
