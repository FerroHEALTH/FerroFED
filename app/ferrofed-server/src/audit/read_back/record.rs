// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! What the read-back compares of an access record: its request id, when it
//! was recorded, the first date it may be deleted on, and its security
//! labels.
//!
//! The request id is the `entity:transaction` of the BALP `AuditEvent`
//! (BALP 1.1.4, `XrequestId`), the gateway's own id of the request and no
//! patient identifier. The period is the `ehds-retention-ends` detail the
//! logging component writes (Regulation (EU) 2025/327 Art 9(2), Annex II
//! 3.4), and the labels are every entity's `securityLabel`, which the
//! repository limits reading by (IHE `RESTful` ATNA §3.81.4.1.3). A record
//! that carries no request id or no period is no access record and is not
//! compared. No specification governs the comparison: our own design.

use ehds_logging::detail::RETENTION_ENDS;
use fhir_types::codec::{Json as _, Path, Value};
use fhir_types::r4::audit_event::{AuditEvent, AuditEventEntityDetailValue};
use fhir_types::r4::coding::Coding;
use ihe_atna::balp::REQUEST_ID;
use jiff::Timestamp;

/// What the gateway wrote of one access record, and what the repository
/// must still hold: the period and the labels.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub(crate) struct Mark {
    /// The first date the record may be deleted on, as the record writes it.
    pub(crate) ends: String,
    /// Every security label of the record, each `<system>|<code>` with
    /// `@<version>` when it names one, sorted.
    pub(crate) labels: Vec<String>,
}

/// One access record, as the read-back keys and compares it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Written {
    /// The gateway's id of the request the record is of.
    pub(crate) request: String,
    /// When the record was recorded.
    pub(crate) recorded: Timestamp,
    /// The period and the labels.
    pub(crate) mark: Mark,
}

impl Written {
    /// The access record `json` writes as FHIR JSON, or `None` when it is no
    /// access record or does not read.
    // NOTE: no specification governs this: our own design; a record that does not read
    // is the spool's to refuse, and the ledger only ever leaves an unread record unchecked.
    pub(crate) fn of_json(json: &[u8]) -> Option<Self> {
        let Ok(Value::Object(object)) = serde_json::from_slice::<Value>(json) else {
            return None;
        };
        let event = AuditEvent::from_json(&object, &mut Path::root("AuditEvent")).ok()?;
        Self::of_event(&event)
    }

    /// The access record `event`, or `None` when it carries no request id,
    /// no period or no reading `recorded`.
    pub(crate) fn of_event(event: &AuditEvent) -> Option<Self> {
        let request = event.entity.iter().find_map(|entity| {
            let kind = entity.r#type.as_ref()?;
            let system = kind.system.as_ref().and_then(|it| it.value.as_deref());
            let code = kind.code.as_ref().and_then(|it| it.value.as_deref());
            (system == Some(REQUEST_ID.system.as_ref()) && code == Some(REQUEST_ID.code.as_ref()))
                .then_some(())?;
            entity
                .what
                .as_ref()?
                .identifier
                .as_ref()?
                .value
                .as_ref()?
                .value
                .clone()
        })?;
        let ends = event
            .entity
            .iter()
            .flat_map(|entity| &entity.detail)
            .find(|detail| detail.r#type.value.as_deref() == Some(RETENTION_ENDS))
            .and_then(|detail| match &detail.value {
                AuditEventEntityDetailValue::String(value) => value.value.clone(),
                AuditEventEntityDetailValue::Base64Binary(_) => None,
            })?;
        let recorded = event.recorded.value.as_deref()?.parse().ok()?;
        let mut labels: Vec<String> = event
            .entity
            .iter()
            .flat_map(|entity| &entity.security_label)
            .map(token)
            .collect();
        labels.sort_unstable();
        Some(Self {
            request,
            recorded,
            mark: Mark { ends, labels },
        })
    }
}

/// `label` as `<system>|<code>`, with `@<version>` when it names one.
fn token(label: &Coding) -> String {
    let system = label
        .system
        .as_ref()
        .and_then(|it| it.value.as_deref())
        .unwrap_or_default();
    let code = label
        .code
        .as_ref()
        .and_then(|it| it.value.as_deref())
        .unwrap_or_default();
    match label.version.as_ref().and_then(|it| it.value.as_deref()) {
        Some(version) => format!("{system}|{code}@{version}"),
        None => format!("{system}|{code}"),
    }
}
