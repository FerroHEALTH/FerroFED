// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The `DocumentReference` search parameters the gateway evaluates on
//! every entry it lists.
//!
//! They are the MyHealth@EU national contact point API's
//! (`myhealth.eu.fhir.ncp-api` 10.0.0-ci, `CapabilityStatementMyHealthEu`),
//! with `date`, which IHE MHD 4.2.5 ITI-67 defines and the guide no longer
//! lists, and `format`, which the guide's Document Retrieval page lets a
//! Responding NCP support (MAY).
//!
//! Each value is read with the FHIR R4 search grammar of `fhir-search`: a
//! token for `category`, `contenttype`, `format`, `status`, `modality` and
//! `anatomical-region`, and a date with its prefix for `creation`, `date`
//! and `period` (FHIR R4 search §3.1.1.4.5, §3.1.1.4.10). Repeated parameters
//! must all match and the comma-separated values of one are alternatives
//! (§3.1.1.4.2). An
//! entry that lacks the element a parameter reads matches none of its
//! values.

use fhir_search::date::{DateError, DateValue, Instants, SearchDate};
use fhir_search::escape::{EscapeError, split, unescape};
use fhir_search::prefix::Prefix;
use fhir_search::token::{Token, TokenError};
use fhir_types::codec::Value;
use jiff::Timestamp;
use jiff::tz::TimeZone;

use super::{LABORATORY_CATEGORIES, LOINC};

/// The IHE MADO 1.0.0 extension the imaging modality is carried in, whose
/// `valueCodeableConcept` `SearchParameterDocumentReferenceModality` reads.
const MODALITY: &str =
    "https://profiles.ihe.net/RAD/MADO/StructureDefinition/ext-R5-DocumentReference.modality";

/// The IHE MADO 1.0.0 extension the anatomical region is carried in, whose
/// `valueCodeableConcept` `SearchParameterDocumentReferenceBodySite` reads.
const BODY_SITE: &str =
    "https://profiles.ihe.net/RAD/MADO/StructureDefinition/ext-R5-DocumentReference.bodySite";

/// The implicit system of `Attachment.contentType`, a code bound to the
/// BCP 13 media types (FHIR R4 `mimetypes`).
const MEDIA_TYPES: &str = "urn:ietf:bcp:13";

/// The implicit system of `MedicationRequest.status` (FHIR R4
/// `medicationrequest-status`).
const PRESCRIPTION_STATUS: &str = "http://hl7.org/fhir/CodeSystem/medicationrequest-status";

/// The implicit system of `Immunization.status` (FHIR R4
/// `immunization-status`, drawn from `event-status`).
const EVENT_STATUS: &str = "http://hl7.org/fhir/event-status";

/// The implicit system of `DocumentReference.status` (FHIR R4
/// `document-reference-status`).
const STATUS: &str = "http://hl7.org/fhir/document-reference-status";

/// Why a search parameter value is refused, naming no value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum CriterionError {
    /// A token value of the parameter `name` is outside the token grammar.
    #[error("a {name} value is not a token of the form [system|]code")]
    Token {
        /// The parameter.
        name: &'static str,
        /// Why the value is refused.
        #[source]
        source: TokenError,
    },
    /// An `_id` value carries an illegal escape.
    #[error("an _id value carries an illegal escape")]
    Id {
        /// Why the value is refused.
        #[source]
        source: EscapeError,
    },
    /// A date value of the parameter `name` is outside the date grammar or
    /// the calendar.
    #[error("a {name} value is not a date with an optional prefix")]
    Date {
        /// The parameter.
        name: &'static str,
        /// Why the value is refused.
        #[source]
        source: DateError,
    },
}

/// One parameter the gateway evaluates, with the values one occurrence ORs.
#[derive(Clone, PartialEq, Eq)]
enum Criterion {
    /// `_id`: the entry's logical id (FHIR R4 `Resource-id`).
    Id(Vec<String>),
    /// `category`: `DocumentReference.category`.
    Category(Vec<Token>),
    /// `contenttype`: `DocumentReference.content.attachment.contentType`.
    ContentType(Vec<Token>),
    /// `format`: `DocumentReference.content.format` (FHIR R4
    /// `DocumentReference-format`).
    Format(Vec<Token>),
    /// `status`: `DocumentReference.status`.
    Status(Vec<Token>),
    /// `modality`: the MADO `modality` extension's `CodeableConcept`.
    Modality(Vec<Token>),
    /// `anatomical-region`: the MADO `bodySite` extension's
    /// `CodeableConcept`.
    AnatomicalRegion(Vec<Token>),
    /// `creation`: `DocumentReference.content.attachment.creation`.
    Creation(Vec<DateValue>),
    /// `date`: `DocumentReference.date`.
    Date(Vec<DateValue>),
    /// `period`: `DocumentReference.context.period`.
    Period(Vec<DateValue>),
    /// `authoredon`: `MedicationRequest.authoredOn`.
    AuthoredOn(Vec<DateValue>),
    /// `status`: `MedicationRequest.status`.
    PrescriptionStatus(Vec<Token>),
    /// `identifier`: `MedicationRequest.identifier`.
    Identifier(Vec<Token>),
    /// `medication`: `MedicationRequest.medicationReference`, each value
    /// the `Medication` id it names.
    Medication(Vec<String>),
    /// `status`: `Immunization.status`.
    ImmunizationStatus(Vec<Token>),
    /// `date`: `Immunization.occurrence` (FHIR R4 `clinical-date`).
    Occurrence(Vec<DateValue>),
    /// `vaccine-code`: `Immunization.vaccineCode`.
    VaccineCode(Vec<Token>),
    /// `target-disease`: `Immunization.protocolApplied.targetDisease`.
    TargetDisease(Vec<Token>),
    /// `identifier`: `Bundle.identifier` (FHIR R4 `Bundle-identifier`).
    BundleIdentifier(Vec<Token>),
}

/// The resource a search's parameters are read for.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Searched {
    /// `DocumentReference`, the document list's.
    #[default]
    Documents,
    /// `MedicationRequest`, the prescription search's.
    Prescriptions,
    /// `Immunization`, the immunisation search's.
    Immunizations,
    /// `Bundle`, the document search's.
    Bundles,
}

/// Every evaluated parameter a search gives: of the document list by
/// default, or of the prescription search ([`Criteria::prescriptions`]).
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Criteria {
    searched: Searched,
    criteria: Vec<Criterion>,
}

impl std::fmt::Debug for Criteria {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let searched = match self.searched {
            Searched::Documents => "DocumentReference",
            Searched::Prescriptions => "MedicationRequest",
            Searched::Immunizations => "Immunization",
            Searched::Bundles => "Bundle",
        };
        f.debug_struct("Criteria")
            .field("searched", &searched)
            .field("criteria", &self.criteria.len())
            .finish()
    }
}

impl Criteria {
    /// The criteria of a prescription search: `authoredon`, `status`,
    /// `identifier` and `medication` (`myhealth.eu.fhir.ncp-api` 10.0.0-ci,
    /// `CapabilityStatementMyHealthEu`), over a `MedicationRequest`.
    #[must_use]
    pub fn prescriptions() -> Self {
        Self {
            searched: Searched::Prescriptions,
            criteria: Vec::new(),
        }
    }

    /// The criteria of an immunisation search: `_id`, `status`, `date`,
    /// `vaccine-code` and `target-disease` (`myhealth.eu.fhir.ncp-api`
    /// 10.0.0-ci, `CapabilityStatementMyHealthEu`), over an `Immunization`.
    #[must_use]
    pub fn immunizations() -> Self {
        Self {
            searched: Searched::Immunizations,
            criteria: Vec::new(),
        }
    }

    /// The criteria of a document search: `identifier`, over a document
    /// `Bundle` (FHIR R4 `Bundle-identifier`).
    #[must_use]
    pub fn bundles() -> Self {
        Self {
            searched: Searched::Bundles,
            criteria: Vec::new(),
        }
    }

    /// Reads the parameter `name` with the value `value` into the criteria.
    ///
    /// Returns `Ok(false)` when `name` is no parameter the gateway
    /// evaluates, so the caller decides what it means.
    ///
    /// # Errors
    ///
    /// A [`CriterionError`] when a value is outside its parameter's grammar.
    pub fn read(&mut self, name: &str, value: &str) -> Result<bool, CriterionError> {
        match self.searched {
            Searched::Prescriptions => return self.read_prescription(name, value),
            Searched::Immunizations => return self.read_immunization(name, value),
            Searched::Bundles if name == "identifier" => {
                self.criteria
                    .push(Criterion::BundleIdentifier(tokens(value, "identifier")?));
                return Ok(true);
            }
            Searched::Bundles => return Ok(false),
            Searched::Documents => {}
        }
        let criterion = match name {
            "_id" => Criterion::Id(ids(value)?),
            "category" => Criterion::Category(tokens(value, "category")?),
            "contenttype" => Criterion::ContentType(tokens(value, "contenttype")?),
            "format" => Criterion::Format(tokens(value, "format")?),
            "status" => Criterion::Status(tokens(value, "status")?),
            "modality" => Criterion::Modality(tokens(value, "modality")?),
            "anatomical-region" => Criterion::AnatomicalRegion(tokens(value, "anatomical-region")?),
            "creation" => Criterion::Creation(dates(value, "creation")?),
            "date" => Criterion::Date(dates(value, "date")?),
            "period" => Criterion::Period(dates(value, "period")?),
            _ => return Ok(false),
        };
        self.criteria.push(criterion);
        Ok(true)
    }

    /// Reads the immunisation search parameter `name` with the value
    /// `value`, as [`Criteria::read`] does.
    fn read_immunization(&mut self, name: &str, value: &str) -> Result<bool, CriterionError> {
        let criterion = match name {
            "_id" => Criterion::Id(ids(value)?),
            "status" => Criterion::ImmunizationStatus(tokens(value, "status")?),
            "date" => Criterion::Occurrence(dates(value, "date")?),
            "vaccine-code" => Criterion::VaccineCode(tokens(value, "vaccine-code")?),
            "target-disease" => Criterion::TargetDisease(tokens(value, "target-disease")?),
            _ => return Ok(false),
        };
        self.criteria.push(criterion);
        Ok(true)
    }

    /// Reads the prescription search parameter `name` with the value
    /// `value`, as [`Criteria::read`] does.
    fn read_prescription(&mut self, name: &str, value: &str) -> Result<bool, CriterionError> {
        let criterion = match name {
            "authoredon" => Criterion::AuthoredOn(dates(value, "authoredon")?),
            "status" => Criterion::PrescriptionStatus(tokens(value, "status")?),
            "identifier" => Criterion::Identifier(tokens(value, "identifier")?),
            "medication" => Criterion::Medication(
                split(value, ',')
                    .iter()
                    .map(|reference| named_medication(reference).to_owned())
                    .collect(),
            ),
            _ => return Ok(false),
        };
        self.criteria.push(criterion);
        Ok(true)
    }

    /// Returns whether `document`, a `DocumentReference` as JSON (or a
    /// `MedicationRequest` for a prescription search), meets every
    /// criterion, the instant `now` deciding an `ap` date.
    #[must_use]
    pub fn selects(&self, document: &Value, now: Timestamp) -> bool {
        self.criteria
            .iter()
            .all(|criterion| criterion.selects(document, now))
    }
}

impl Criterion {
    /// Whether `document` meets one of the values.
    fn selects(&self, document: &Value, now: Timestamp) -> bool {
        match self {
            Self::Id(ids) => document
                .get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| ids.iter().any(|wanted| wanted == id)),
            Self::Category(tokens) => {
                concepts(items(document, "category")).any(|coding| categorised(tokens, coding))
            }
            Self::ContentType(tokens) => attachments(document)
                .filter_map(|attachment| attachment.get("contentType")?.as_str())
                .any(|media| {
                    tokens
                        .iter()
                        .any(|token| code_matches(token, MEDIA_TYPES, media, true))
                }),
            Self::Format(tokens) => items(document, "content")
                .filter_map(|content| content.get("format"))
                .any(|coding| coded(tokens, coding)),
            Self::Status(tokens) => {
                document
                    .get("status")
                    .and_then(Value::as_str)
                    .is_some_and(|status| {
                        tokens
                            .iter()
                            .any(|token| code_matches(token, STATUS, status, false))
                    })
            }
            Self::Modality(tokens) => valued(document, MODALITY, tokens),
            Self::AnatomicalRegion(tokens) => valued(document, BODY_SITE, tokens),
            Self::Creation(values) => attachments(document)
                .filter_map(|attachment| attachment.get("creation")?.as_str())
                .filter_map(point)
                .any(|target| values.iter().any(|value| dated(value, target, now))),
            Self::Date(values) => document
                .get("date")
                .and_then(Value::as_str)
                .and_then(point)
                .is_some_and(|target| values.iter().any(|value| dated(value, target, now))),
            Self::Period(values) => document
                .get("context")
                .and_then(|context| context.get("period"))
                .and_then(period)
                .is_some_and(|target| values.iter().any(|value| dated(value, target, now))),
            Self::AuthoredOn(values) => document
                .get("authoredOn")
                .and_then(Value::as_str)
                .and_then(point)
                .is_some_and(|target| values.iter().any(|value| dated(value, target, now))),
            Self::PrescriptionStatus(tokens) => document
                .get("status")
                .and_then(Value::as_str)
                .is_some_and(|status| {
                    tokens
                        .iter()
                        .any(|token| code_matches(token, PRESCRIPTION_STATUS, status, false))
                }),
            Self::Identifier(tokens) => items(document, "identifier").any(|identifier| {
                let system = identifier.get("system").and_then(Value::as_str);
                let value = identifier.get("value").and_then(Value::as_str);
                tokens.iter().any(|token| names(token, system, value))
            }),
            Self::Medication(ids) => document
                .get("medicationReference")
                .and_then(|reference| reference.get("reference"))
                .and_then(Value::as_str)
                .filter(|reference| !reference.starts_with('#'))
                .is_some_and(|reference| {
                    let held = named_medication(reference);
                    ids.iter().any(|id| id == held)
                }),
            Self::ImmunizationStatus(tokens) => document
                .get("status")
                .and_then(Value::as_str)
                .is_some_and(|status| {
                    tokens
                        .iter()
                        .any(|token| code_matches(token, EVENT_STATUS, status, false))
                }),
            // NOTE: FHIR R4 clinical-date reads Immunization.occurrence; an occurrenceString is no
            // date, so it matches no value.
            Self::Occurrence(values) => document
                .get("occurrenceDateTime")
                .and_then(Value::as_str)
                .and_then(point)
                .is_some_and(|target| values.iter().any(|value| dated(value, target, now))),
            Self::VaccineCode(tokens) => concepts(document.get("vaccineCode").into_iter())
                .any(|coding| coded(tokens, coding)),
            Self::BundleIdentifier(tokens) => {
                document.get("identifier").is_some_and(|identifier| {
                    let system = identifier.get("system").and_then(Value::as_str);
                    let value = identifier.get("value").and_then(Value::as_str);
                    tokens.iter().any(|token| names(token, system, value))
                })
            }
            Self::TargetDisease(tokens) => concepts(
                items(document, "protocolApplied")
                    .flat_map(|applied| items(applied, "targetDisease")),
            )
            .any(|coding| coded(tokens, coding)),
        }
    }
}

/// The `Medication` id a reference names: the part after its last
/// `Medication/`, or the reference itself when it names no type (FHIR R4
/// search §3.1.1.4.11: `[id]`, `[type]/[id]` or an absolute URL).
// NOTE: no specification governs this: our own design; a member's absolute base is not the
// face's, so a reference is compared by the Medication id it ends in.
fn named_medication(reference: &str) -> &str {
    reference
        .rsplit_once("Medication/")
        .map_or(reference, |(_, id)| id)
}

/// The ids of one occurrence of `_id`, each unescaped.
fn ids(value: &str) -> Result<Vec<String>, CriterionError> {
    split(value, ',')
        .iter()
        .map(|part| unescape(part).map_err(|source| CriterionError::Id { source }))
        .collect()
}

/// The token values of one occurrence of `name`.
fn tokens(value: &str, name: &'static str) -> Result<Vec<Token>, CriterionError> {
    split(value, ',')
        .iter()
        .map(|part| Token::parse(part).map_err(|source| CriterionError::Token { name, source }))
        .collect()
}

/// The date values of one occurrence of `name`.
fn dates(value: &str, name: &'static str) -> Result<Vec<DateValue>, CriterionError> {
    split(value, ',')
        .iter()
        .map(|part| DateValue::parse(part).map_err(|source| CriterionError::Date { name, source }))
        .collect()
}

/// The members of the array `name` of `value`, none when it has none.
fn items<'a>(value: &'a Value, name: &str) -> impl Iterator<Item = &'a Value> {
    value
        .get(name)
        .and_then(Value::as_array)
        .unwrap_or_default()
        .iter()
}

/// Every `content.attachment` of `document`.
fn attachments(document: &Value) -> impl Iterator<Item = &Value> {
    items(document, "content").filter_map(|content| content.get("attachment"))
}

/// Every extension of `document` with the URL `url`.
fn extensions<'a>(document: &'a Value, url: &'a str) -> impl Iterator<Item = &'a Value> {
    items(document, "extension")
        .filter(move |extension| extension.get("url").and_then(Value::as_str) == Some(url))
}

/// Whether the `valueCodeableConcept` of an extension of `document` with
/// the URL `url` holds a coding that meets one of `tokens`.
fn valued(document: &Value, url: &str, tokens: &[Token]) -> bool {
    concepts(extensions(document, url).filter_map(|e| e.get("valueCodeableConcept")))
        .any(|coding| coded(tokens, coding))
}

/// Every coding of the `CodeableConcept`s `concepts`.
fn concepts<'a>(concepts: impl Iterator<Item = &'a Value>) -> impl Iterator<Item = &'a Value> {
    concepts.flat_map(|concept| items(concept, "coding"))
}

/// Whether the `Coding` `coding` meets one of `tokens` (§3.1.1.4.10).
fn coded(tokens: &[Token], coding: &Value) -> bool {
    let system = coding.get("system").and_then(Value::as_str);
    let code = coding.get("code").and_then(Value::as_str);
    tokens.iter().any(|token| names(token, system, code))
}

/// Whether the `category` `Coding` `coding` meets one of `tokens`.
///
/// A laboratory category meets a token for either code of
/// [`LABORATORY_CATEGORIES`].
// NOTE: draft EEHRxF Annex VIII documentCategory names "11502-2 'Laboratory report' or 70004-7
// 'Diagnostic study note'" for one category, so a search for either finds both.
fn categorised(tokens: &[Token], coding: &Value) -> bool {
    let system = coding.get("system").and_then(Value::as_str);
    let code = coding.get("code").and_then(Value::as_str);
    let laboratory =
        system == Some(LOINC) && code.is_some_and(|code| LABORATORY_CATEGORIES.contains(&code));
    if laboratory {
        LABORATORY_CATEGORIES
            .iter()
            .any(|code| tokens.iter().any(|token| names(token, system, Some(code))))
    } else {
        tokens.iter().any(|token| names(token, system, code))
    }
}

/// The value of one `category` occurrence a member is asked with.
///
/// It is the value as given, with the other code of
/// [`LABORATORY_CATEGORIES`] added as an alternative to a value that names
/// one of them, so a member's own search finds what [`categorised`]
/// selects.
pub(super) fn widened_category(value: &str) -> String {
    let mut parts = split(value, ',');
    let mut added = Vec::new();
    for part in &parts {
        for (one, other) in [
            (LABORATORY_CATEGORIES[0], LABORATORY_CATEGORIES[1]),
            (LABORATORY_CATEGORIES[1], LABORATORY_CATEGORIES[0]),
        ] {
            let partner = if part.as_str() == one {
                other.to_owned()
            } else if part
                .strip_prefix(LOINC)
                .and_then(|rest| rest.strip_prefix('|'))
                == Some(one)
            {
                format!("{LOINC}|{other}")
            } else {
                continue;
            };
            if !parts.contains(&partner) && !added.contains(&partner) {
                added.push(partner);
            }
        }
    }
    parts.extend(added);
    parts.join(",")
}

/// Whether the coding with `system` and `code` meets `token`.
fn names(token: &Token, system: Option<&str>, code: Option<&str>) -> bool {
    match token {
        Token::Code(wanted) => code == Some(wanted.as_str()),
        Token::SystemCode {
            system: wanted_system,
            code: wanted,
        } => system == Some(wanted_system.as_str()) && code == Some(wanted.as_str()),
        Token::NoSystem(wanted) => system.is_none() && code == Some(wanted.as_str()),
        Token::System(wanted_system) => system == Some(wanted_system.as_str()),
    }
}

/// Whether the `code` element `code`, whose system is the implicit
/// `system` of its binding, meets `token` (§3.1.1.4.10), ignoring ASCII
/// case when `folded`.
fn code_matches(token: &Token, system: &str, code: &str, folded: bool) -> bool {
    let same = |wanted: &str| {
        if folded {
            wanted.eq_ignore_ascii_case(code)
        } else {
            wanted == code
        }
    };
    match token {
        Token::Code(wanted) => same(wanted),
        Token::SystemCode {
            system: wanted_system,
            code: wanted,
        } => wanted_system == system && same(wanted),
        Token::NoSystem(_) => false,
        Token::System(wanted_system) => wanted_system == system,
    }
}

/// The span `[from, until)` a target element covers on the UTC time line,
/// each end open when `None`.
#[derive(Debug, Clone, Copy)]
struct Span {
    from: Option<Timestamp>,
    until: Option<Timestamp>,
}

/// The span of a FHIR `instant`, `dateTime` or `date` at its precision.
// NOTE: FHIR R4 search §3.1.1.4.7: a time without an offset is read in the server's zone, and
// the gateway's is UTC; an element outside the date form spans nothing and matches no value.
fn point(text: &str) -> Option<Span> {
    let instants = SearchDate::parse(text)
        .ok()?
        .instants(&TimeZone::UTC)
        .ok()?;
    Some(Span {
        from: Some(instants.from()),
        until: instants.until(),
    })
}

/// The span of a FHIR `Period`: from its start's first instant to the end
/// of its end, an absent end open (FHIR R4 `Period`).
fn period(period: &Value) -> Option<Span> {
    let start = period.get("start").and_then(Value::as_str);
    let end = period.get("end").and_then(Value::as_str);
    if start.is_none() && end.is_none() {
        return None;
    }
    let from = match start {
        Some(start) => Some(point(start)?.from?),
        None => None,
    };
    let until = match end {
        Some(end) => point(end)?.until,
        None => None,
    };
    Some(Span { from, until })
}

/// Whether `target` meets the date value `value` by its prefix
/// (§3.1.1.4.5), `now` deciding an `ap` margin.
fn dated(value: &DateValue, target: Span, now: Timestamp) -> bool {
    let Ok(search) = value.date().instants(&TimeZone::UTC) else {
        return false;
    };
    // NOTE: an open end lies before or after every instant.
    let starts_before = |a: Option<Timestamp>, b: Timestamp| a.is_none_or(|a| a < b);
    let ends_after = |a: Option<Timestamp>, b: Option<Timestamp>| match (a, b) {
        (None, Some(_)) => true,
        (_, None) => false,
        (Some(a), Some(b)) => a > b,
    };
    let contained =
        !starts_before(target.from, search.from()) && !ends_after(target.until, search.until());
    match value.prefix() {
        Prefix::Eq => contained,
        Prefix::Ne => !contained,
        Prefix::Gt => ends_after(target.until, search.until()),
        Prefix::Lt => starts_before(target.from, search.from()),
        Prefix::Ge => contained || ends_after(target.until, search.until()),
        Prefix::Le => contained || starts_before(target.from, search.from()),
        Prefix::Sa => search
            .until()
            .is_some_and(|until| target.from.is_some_and(|from| from >= until)),
        Prefix::Eb => target.until.is_some_and(|until| until <= search.from()),
        Prefix::Ap => value
            .date()
            .approximate(&TimeZone::UTC, now)
            .is_ok_and(|margin| overlaps(target, margin)),
    }
}

/// Whether `target` overlaps the instants `range`.
fn overlaps(target: Span, range: Instants) -> bool {
    let before_end = match (target.from, range.until()) {
        (Some(from), Some(until)) => from < until,
        _ => true,
    };
    let after_start = target.until.is_none_or(|until| until > range.from());
    before_end && after_start
}

#[cfg(test)]
mod tests {
    use super::Criteria;
    use fhir_types::codec::Value;
    use jiff::Timestamp;

    #[expect(
        clippy::disallowed_types,
        reason = "the test's fixtures and wire assertions are JSON"
    )]
    fn document() -> Value {
        Value::from_serde_json(serde_json::json!({
            "resourceType": "DocumentReference",
            "status": "current",
            "date": "2026-10-21T08:00:00Z",
            "category": [{"coding": [{"system": "http://loinc.org", "code": "18719-5"}]}],
            "extension": [
                {
                    "url": "https://profiles.ihe.net/RAD/MADO/StructureDefinition/ext-R5-DocumentReference.modality",
                    "valueCodeableConcept": {"coding": [{"system": "http://dicom.nema.org/resources/ontology/DCM", "code": "MR"}]}
                },
                {
                    "url": "https://profiles.ihe.net/RAD/MADO/StructureDefinition/ext-R5-DocumentReference.bodySite",
                    "valueCodeableConcept": {"coding": [{"system": "http://snomed.info/sct", "code": "72696002"}]}
                }
            ],
            "content": [{"attachment": {"contentType": "application/pdf", "creation": "2026-10-20"}}],
            "context": {"period": {"start": "2026-10-01", "end": "2026-10-05"}}
        }))
    }

    fn selects(query: &[(&str, &str)]) -> bool {
        let mut criteria = Criteria::default();
        for (name, value) in query {
            assert_eq!(criteria.read(name, value), Ok(true), "{name}");
        }
        criteria.selects(&document(), Timestamp::UNIX_EPOCH)
    }

    #[test]
    fn each_parameter_selects_the_document_it_describes() {
        for query in [
            [("category", "http://loinc.org|18719-5")],
            [("category", "18719-5,other")],
            [("contenttype", "application/PDF")],
            [("contenttype", "urn:ietf:bcp:13|application/pdf")],
            [("status", "current")],
            [("modality", "MR")],
            [("anatomical-region", "http://snomed.info/sct|72696002")],
            [("creation", "2026-10")],
            [("creation", "ge2026-10-20")],
            [("date", "2026-10-21")],
            [("date", "lt2026-10-22")],
            [("period", "2026-10")],
            [("period", "sa2026-09-30")],
            [("period", "eb2026-10-06")],
        ] {
            assert!(selects(&query), "{query:?}");
        }
    }

    #[test]
    fn each_parameter_excludes_a_document_it_does_not_describe() {
        for query in [
            [("category", "http://snomed.info/sct|18719-5")],
            [("contenttype", "image/png")],
            [("contenttype", "|application/pdf")],
            [("status", "superseded")],
            [("modality", "CT")],
            [("anatomical-region", "1")],
            [("creation", "2026-11")],
            [("date", "gt2026-10-21")],
            [("period", "2026-10-03")],
            [("period", "sa2026-10-01")],
            [("date", "ne2026-10-21")],
        ] {
            assert!(!selects(&query), "{query:?}");
        }
    }

    #[test]
    #[expect(
        clippy::disallowed_types,
        reason = "the test's fixtures and wire assertions are JSON"
    )]
    fn an_id_selects_the_entry_it_names() {
        let named = Value::from_serde_json(serde_json::json!({"id": "abc"}));
        for (value, selected) in [("abc", true), ("x,abc", true), ("abd", false)] {
            let mut criteria = Criteria::default();
            assert_eq!(criteria.read("_id", value), Ok(true));
            assert_eq!(
                criteria.selects(&named, Timestamp::UNIX_EPOCH),
                selected,
                "{value}"
            );
        }
    }

    #[test]
    #[expect(
        clippy::disallowed_types,
        reason = "the test's fixtures and wire assertions are JSON"
    )]
    fn the_r5_cross_version_extensions_mado_replaced_match_no_value() {
        let older = Value::from_serde_json(serde_json::json!({
            "resourceType": "DocumentReference",
            "extension": [
                {
                    "url": "http://hl7.org/fhir/5.0/StructureDefinition/extension-DocumentReference.modality",
                    "valueCodeableConcept": {"coding": [{"code": "MR"}]}
                },
                {
                    "url": "http://hl7.org/fhir/5.0/StructureDefinition/extension-DocumentReference.bodySite",
                    "extension": [{"url": "concept", "valueCodeableConcept": {"coding": [{"code": "72696002"}]}}]
                }
            ]
        }));
        for (name, value) in [("modality", "MR"), ("anatomical-region", "72696002")] {
            let mut criteria = Criteria::default();
            assert_eq!(criteria.read(name, value), Ok(true), "{name}");
            assert!(!criteria.selects(&older, Timestamp::UNIX_EPOCH), "{name}");
        }
    }

    #[test]
    fn repetitions_are_anded() {
        assert!(!selects(&[("status", "current"), ("modality", "CT")]));
        assert!(selects(&[("status", "current"), ("modality", "MR")]));
    }

    #[test]
    #[expect(
        clippy::disallowed_types,
        reason = "the test's fixtures and wire assertions are JSON"
    )]
    fn a_document_without_the_element_matches_no_value() {
        let mut criteria = Criteria::default();
        assert_eq!(criteria.read("period", "2026"), Ok(true));
        let bare = Value::from_serde_json(serde_json::json!({"resourceType": "DocumentReference"}));
        assert!(!criteria.selects(&bare, Timestamp::UNIX_EPOCH));
    }

    #[test]
    fn a_malformed_value_is_refused_and_an_unknown_name_is_not_read() {
        let mut criteria = Criteria::default();
        assert!(criteria.read("date", "2026-13").is_err());
        assert!(criteria.read("status", "|").is_err());
        assert_eq!(criteria.read("subject", "x"), Ok(false));
        // NCPeH API 10.0.0-ci replaced the guide's own `bodysite` with MADO's `anatomical-region`.
        assert_eq!(criteria.read("bodysite", "72696002"), Ok(false));
    }

    #[expect(
        clippy::disallowed_types,
        reason = "the test's fixtures and wire assertions are JSON"
    )]
    fn categorised(code: &str, value: &str) -> bool {
        let document = Value::from_serde_json(serde_json::json!({
            "category": [{"coding": [
                {"system": "http://loinc.org", "code": code},
                {"system": "http://hl7.eu/fhir/health-data-api/CodeSystem/eehrxf-document-priority-category-cs", "code": "Laboratory-Reports"}
            ]}]
        }));
        let mut criteria = Criteria::default();
        assert_eq!(criteria.read("category", value), Ok(true), "{value}");
        criteria.selects(&document, Timestamp::UNIX_EPOCH)
    }

    #[test]
    fn either_laboratory_category_of_annex_viii_finds_both() {
        for code in ["11502-2", "70004-7"] {
            for value in [
                "11502-2",
                "70004-7",
                "http://loinc.org|11502-2",
                "http://loinc.org|70004-7",
                "http://hl7.eu/fhir/health-data-api/CodeSystem/eehrxf-document-priority-category-cs|Laboratory-Reports",
            ] {
                assert!(categorised(code, value), "{code} {value}");
            }
            for value in [
                "http://snomed.info/sct|70004-7",
                "60591-5",
                "http://loinc.org|18748-4",
            ] {
                assert!(!categorised(code, value), "{code} {value}");
            }
        }
    }

    #[test]
    fn another_category_is_not_widened() {
        assert!(!categorised("60591-5", "11502-2"));
        assert_eq!("60591-5,x", super::widened_category("60591-5,x"));
    }

    #[test]
    fn a_laboratory_category_a_member_is_asked_with_names_both() {
        for (given, asked) in [
            ("70004-7", "70004-7,11502-2"),
            (
                "http://loinc.org|11502-2",
                "http://loinc.org|11502-2,http://loinc.org|70004-7",
            ),
            ("11502-2,70004-7", "11502-2,70004-7"),
            (
                "x,http://loinc.org|70004-7",
                "x,http://loinc.org|70004-7,http://loinc.org|11502-2",
            ),
        ] {
            assert_eq!(asked, super::widened_category(given), "{given}");
        }
    }

    #[expect(
        clippy::disallowed_types,
        reason = "the test's fixtures and wire assertions are JSON"
    )]
    fn prescription() -> Value {
        Value::from_serde_json(serde_json::json!({
            "resourceType": "MedicationRequest",
            "status": "active",
            "authoredOn": "2026-10-21T08:00:00Z",
            "identifier": [{"system": "urn:oid:2.999.5", "value": "rx-1"}],
            "medicationReference": {"reference": "Medication/med-1"}
        }))
    }

    fn prescribed(query: &[(&str, &str)]) -> bool {
        let mut criteria = Criteria::prescriptions();
        for (name, value) in query {
            assert_eq!(criteria.read(name, value), Ok(true), "{name}");
        }
        criteria.selects(&prescription(), Timestamp::UNIX_EPOCH)
    }

    #[test]
    fn each_prescription_parameter_selects_the_prescription_it_describes() {
        for query in [
            [("authoredon", "2026-10-21")],
            [("authoredon", "ge2026-10")],
            [("status", "active")],
            [(
                "status",
                "http://hl7.org/fhir/CodeSystem/medicationrequest-status|active",
            )],
            [("status", "stopped,active")],
            [("identifier", "urn:oid:2.999.5|rx-1")],
            [("identifier", "rx-1")],
            [("medication", "Medication/med-1")],
            [("medication", "med-1")],
            [(
                "medication",
                "https://fhir.example.org/base/Medication/med-1",
            )],
        ] {
            assert!(prescribed(&query), "{query:?}");
        }
    }

    #[test]
    fn each_prescription_parameter_excludes_a_prescription_it_does_not_describe() {
        for query in [
            [("authoredon", "lt2026-10-21")],
            [("status", "completed")],
            [("status", "http://snomed.info/sct|active")],
            [("identifier", "urn:oid:2.999.6|rx-1")],
            [("medication", "Medication/med-2")],
        ] {
            assert!(!prescribed(&query), "{query:?}");
        }
    }

    #[test]
    #[expect(
        clippy::disallowed_types,
        reason = "the test's fixtures and wire assertions are JSON"
    )]
    fn a_contained_or_coded_medication_matches_no_reference() {
        for medication in [
            serde_json::json!({"medicationReference": {"reference": "#med-1"}}),
            serde_json::json!({"medicationCodeableConcept": {"coding": [{"code": "med-1"}]}}),
        ] {
            let mut criteria = Criteria::prescriptions();
            assert_eq!(criteria.read("medication", "med-1"), Ok(true));
            let held = Value::from_serde_json(medication);
            assert!(!criteria.selects(&held, Timestamp::UNIX_EPOCH));
        }
    }

    #[test]
    fn prescription_repetitions_are_anded_and_a_malformed_value_is_refused() {
        assert!(!prescribed(&[("status", "active"), ("authoredon", "2025")]));
        let mut criteria = Criteria::prescriptions();
        assert!(criteria.read("authoredon", "2026-13").is_err());
        assert!(criteria.read("status", "|").is_err());
        assert_eq!(criteria.read("intent", "order"), Ok(false));
    }

    #[test]
    #[expect(
        clippy::disallowed_types,
        reason = "the test's fixtures and wire assertions are JSON"
    )]
    fn a_bundle_identifier_selects_the_document_it_names() {
        let document = Value::from_serde_json(serde_json::json!({
            "resourceType": "Bundle",
            "identifier": {"system": "urn:ietf:rfc:3986", "value": "urn:uuid:1"}
        }));
        for (value, selected) in [
            ("urn:ietf:rfc:3986|urn:uuid:1", true),
            ("urn:uuid:1", true),
            ("urn:ietf:rfc:3986|urn:uuid:2", false),
        ] {
            let mut criteria = Criteria::bundles();
            assert_eq!(criteria.read("identifier", value), Ok(true));
            assert_eq!(
                criteria.selects(&document, Timestamp::UNIX_EPOCH),
                selected,
                "{value}"
            );
        }
        assert_eq!(Criteria::bundles().read("type", "document"), Ok(false));
    }
}
