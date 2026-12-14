// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The search of a patient's electronic prescriptions on the FHIR face
//! (Regulation (EU) 2025/327 Art 14(1)(b), Annex II 2.1).
//!
//! `GET {fhir-base}/MedicationRequest?patient.identifier=system|value` is
//! the search-type interaction the HL7 Europe EU Health Data API
//! 1.0.0-ballot `EEHRxF-ResourceAccessProvider` defines for
//! `MedicationRequest`, by the patient. It names the patient by an
//! identifier with its system, as `$summary` and the document list do, so the
//! patient is always the one an identity service confirms (§5.2, N32), or by
//! `patient`, the id a lookup answered, as the document list does. The
//! MyHealth@EU `NCPeH` API 10.0.0-ci parameters beside the patient,
//! `authoredon`, `status`, `identifier` and `medication`, are evaluated by
//! the gateway on every prescription it lists ([`Criteria::prescriptions`]). Each
//! member that serves prescriptions is asked at its own endpoint, in the HL7
//! Europe Medication Prescription and Dispense 1.0.0 profiles, and each
//! prescription it answers is passed through as an equal JSON value, every
//! number in the member's text, with one `Provenance` naming it
//! ([`searchset`]). The member's pages are read by [`page`], and each
//! prescription served is held to the MyHealth@EU ePrescription profile by
//! [`conform`].
//!
//! The answer is paged by the gateway (FHIR R4 `http.html` §3.1.0.14): a
//! `_count` bounds a page (FHIR R4 search §3.1.1.5.3) and the `next` link
//! carries the position of the following one in [`OFFSET`], a parameter of
//! the gateway's own, so no page state is held between requests. The
//! parameter's name and the order of the matches, member by member in
//! endpoint order and each member's in its own order, are our own design: no
//! specification governs them.
//!
//! The FHIR R4 search and `RESTful` API pages cited here are read from the
//! vendored 4.0.1 copies, `docs/specs/fhir-r4/search.html` and
//! `docs/specs/fhir-r4/http.html`.

pub mod conform;
pub mod mapped;
pub mod page;
pub mod searchset;

use crate::face::FHIR_JSON;
use crate::list::criteria::{Criteria, CriterionError};
use crate::list::{Subject, Unnamed};

/// The resource type searched.
pub const RESOURCE: &str = "MedicationRequest";

/// The search parameter that names the patient, chained to its identifier
/// (FHIR R4 search §3.1.1.4.15 Chained parameters).
pub const PATIENT_IDENTIFIER: &str = "patient.identifier";

/// The search parameter that names the patient by the id a lookup
/// answered (FHIR R4 `clinical-patient`).
pub const PATIENT: &str = "patient";

/// The parameter that bounds a page (FHIR R4 search §3.1.1.5.3).
pub const COUNT: &str = "_count";

/// The gateway's own paging parameter, which a `next` link it wrote sets.
///
/// Its value is the position, among every match, of the first match of the
/// page. FHIR R4 search §3.1.1.6 has a server's own parameter start with a
/// `-`.
pub const OFFSET: &str = "-offset";

/// The `_format` values that ask for FHIR JSON.
const JSON_FORMATS: [&str; 3] = ["json", "application/json", FHIR_JSON];

/// The patient a prescription search names, and the page it asks for.
#[derive(Clone, PartialEq, Eq)]
pub struct SearchRequest {
    subject: Subject,
    criteria: Criteria,
    evaluated: Vec<(String, String)>,
    count: Option<usize>,
    offset: usize,
}

impl std::fmt::Debug for SearchRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SearchRequest")
            .field("subject", &self.subject)
            .field("criteria", &self.criteria)
            .field("count", &self.count)
            .field("offset", &self.offset)
            .finish_non_exhaustive()
    }
}

impl From<Unnamed> for SearchRefusal {
    fn from(unnamed: Unnamed) -> Self {
        match unnamed {
            Unnamed::Several => Self::Several,
            Unnamed::Unqualified => Self::Unqualified,
        }
    }
}

/// Why a prescription search is refused, naming no value it carries.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum SearchRefusal {
    /// The search names neither `patient.identifier` nor `patient`, nor,
    /// where the search takes `_id`, one resource by it.
    #[error(
        "the search names the patient by patient.identifier=system|value or patient=Patient/id"
    )]
    NoPatient,
    /// The patient is named more than once, or several patients are.
    #[error("the search names one patient")]
    Several,
    /// The identifier has no system or no value.
    #[error("the identifier names its system and its value as system|value")]
    Unqualified,
    /// `_count` or `-offset` is no whole number, or is given twice, or the
    /// search pages nothing.
    #[error("_count and -offset are each one whole number, on a search that pages")]
    Paging,
    /// The search carries a parameter or a modifier the face does not take.
    #[error(
        "the search takes the patient, the parameters its resource's search names in the \
         capability statement and _format alone, with no modifier"
    )]
    Parameter,
    /// A value is outside its parameter's grammar.
    #[error(transparent)]
    Value(#[from] CriterionError),
    /// The `_format` asks for something other than FHIR JSON.
    #[error("the face answers application/fhir+json alone")]
    Format,
}

impl SearchRequest {
    /// Returns how the search names its patient: by
    /// [`Subject::Identifier`] or [`Subject::Patient`].
    #[must_use]
    pub fn subject(&self) -> &Subject {
        &self.subject
    }

    /// Returns whether `prescription`, a `MedicationRequest` as JSON, meets
    /// every parameter the search gives beside the patient, the instant
    /// `now` deciding an `ap` date.
    #[must_use]
    pub fn selects(&self, prescription: &fhir_types::codec::Value, now: jiff::Timestamp) -> bool {
        self.criteria.selects(prescription, now)
    }

    /// Returns the most matches a page carries, or `None` when the search
    /// set no `_count`, which answers every match on one page.
    #[must_use]
    pub fn count(&self) -> Option<usize> {
        self.count
    }

    /// Returns the position, among every match, of the page's first match.
    #[must_use]
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// Reads the search from the query string `query` of a `GET`.
    ///
    /// # Errors
    ///
    /// The [`SearchRefusal`] the search is answered with.
    pub fn from_query(query: Option<&str>) -> Result<Self, SearchRefusal> {
        Self::over(query, (Criteria::prescriptions(), true))
    }

    /// Reads the search of another resource of the patient from the query
    /// string `query` of a `GET`, its parameters beside the patient read
    /// by `criteria`, and `_count` and `-offset` taken when it is `paged`.
    /// One `_id` of one value with no patient names the resource's patient
    /// through the record of the id, as a read by id does.
    ///
    /// # Errors
    ///
    /// The [`SearchRefusal`] the search is answered with.
    pub fn over(
        query: Option<&str>,
        (mut criteria, paged): (Criteria, bool),
    ) -> Result<Self, SearchRefusal> {
        let pairs = url::form_urlencoded::parse(query.unwrap_or_default().as_bytes());
        let mut subject = None;
        let (mut count, mut offset) = (None, None);
        let mut evaluated = Vec::new();
        for (name, value) in pairs {
            match &*name {
                PATIENT_IDENTIFIER | PATIENT => {
                    Subject::read(&mut subject, &name, &value)?;
                }
                COUNT | OFFSET if !paged => return Err(SearchRefusal::Paging),
                COUNT => once(&mut count, &value)?,
                OFFSET => once(&mut offset, &value)?,
                "_format" => {
                    if !JSON_FORMATS.contains(&&*value) {
                        return Err(SearchRefusal::Format);
                    }
                }
                other => {
                    if !criteria.read(other, &value)? {
                        return Err(SearchRefusal::Parameter);
                    }
                    evaluated.push((other.to_owned(), value.into_owned()));
                }
            }
        }
        // NOTE: no specification governs this: our own design; one `_id` of one value names the
        // resource's patient through the record of the id, as a read by id does.
        let subject = match (subject, evaluated.as_slice()) {
            (Some(subject), _) => subject,
            (None, [(name, id)]) if name == "_id" && !id.contains(',') => {
                Subject::Document(id.clone())
            }
            (None, _) => return Err(SearchRefusal::NoPatient),
        };
        Ok(Self {
            subject,
            criteria,
            evaluated,
            count,
            offset: offset.unwrap_or_default(),
        })
    }

    /// The search a read of the resource `id` runs, its parameters read by
    /// `criteria`: its patient named by the id, and the resource the id
    /// names selected.
    ///
    /// # Errors
    ///
    /// [`SearchRefusal::Value`] when `id` is no `_id` value.
    pub fn read(id: &str, mut criteria: Criteria) -> Result<Self, SearchRefusal> {
        let escaped = fhir_search::escape::escape(id);
        criteria.read("_id", &escaped)?;
        Ok(Self {
            subject: Subject::Document(id.to_owned()),
            criteria,
            evaluated: vec![("_id".to_owned(), escaped)],
            count: None,
            offset: 0,
        })
    }

    /// Returns the query string of the page that starts at `offset`, every
    /// parameter the search used in it, for a `self` or a `next` link (FHIR
    /// R4 search §3.1.1.6).
    #[must_use]
    pub fn page_query(&self, offset: usize) -> String {
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        match &self.subject {
            Subject::Identifier { system, value } => {
                query.append_pair(PATIENT_IDENTIFIER, &format!("{system}|{value}"));
            }
            Subject::Patient(reference) | Subject::Document(reference) => {
                query.append_pair(PATIENT, reference);
            }
        }
        for (name, value) in &self.evaluated {
            query.append_pair(name, value);
        }
        if let Some(count) = self.count {
            query.append_pair(COUNT, &count.to_string());
        }
        if offset > 0 {
            query.append_pair(OFFSET, &offset.to_string());
        }
        query.finish()
    }
}

/// Reads `value` into `slot` as a whole number, once.
fn once(slot: &mut Option<usize>, value: &str) -> Result<(), SearchRefusal> {
    let read = value.parse().map_err(|_unread| SearchRefusal::Paging)?;
    if slot.replace(read).is_some() {
        return Err(SearchRefusal::Paging);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{SearchRefusal, SearchRequest, Subject};

    #[test]
    fn the_patient_and_the_page_are_read() {
        let read = SearchRequest::from_query(Some(
            "patient.identifier=urn%3Aoid%3A2.999.1%7Csynthetic-1&_count=2&-offset=4&_format=json",
        ))
        .unwrap();
        assert_eq!(
            read.subject(),
            &Subject::Identifier {
                system: "urn:oid:2.999.1".to_owned(),
                value: "synthetic-1".to_owned()
            }
        );
        assert_eq!(read.count(), Some(2));
        assert_eq!(read.offset(), 4);
        let plain = SearchRequest::from_query(Some("patient.identifier=urn%3Aoid%3A2.999.1%7Cs-1"))
            .unwrap();
        assert_eq!((plain.count(), plain.offset()), (None, 0));
    }

    #[test]
    fn a_page_query_names_every_parameter_the_search_used() {
        let read = SearchRequest::from_query(Some(
            "patient.identifier=urn%3Aoid%3A2.999.1%7Cs-1&_count=2",
        ))
        .unwrap();
        assert_eq!(
            read.page_query(0),
            "patient.identifier=urn%3Aoid%3A2.999.1%7Cs-1&_count=2"
        );
        assert_eq!(
            read.page_query(2),
            "patient.identifier=urn%3Aoid%3A2.999.1%7Cs-1&_count=2&-offset=2"
        );
    }

    #[test]
    fn every_other_form_is_refused() {
        for (query, refusal) in [
            ("", SearchRefusal::NoPatient),
            ("_count=2", SearchRefusal::NoPatient),
            ("patient.identifier=synthetic-1", SearchRefusal::Unqualified),
            (
                "patient.identifier=%7Csynthetic-1",
                SearchRefusal::Unqualified,
            ),
            ("patient.identifier=a%7Cb,a%7Cc", SearchRefusal::Several),
            (
                "patient.identifier=a%7Cb&patient.identifier=a%7Cc",
                SearchRefusal::Several,
            ),
            ("patient.identifier=a%7Cb&_count=-1", SearchRefusal::Paging),
            ("patient.identifier=a%7Cb&_count=two", SearchRefusal::Paging),
            (
                "patient.identifier=a%7Cb&_count=1&_count=2",
                SearchRefusal::Paging,
            ),
            ("patient.identifier=a%7Cb&-offset=x", SearchRefusal::Paging),
            (
                "patient.identifier=a%7Cb&intent=order",
                SearchRefusal::Parameter,
            ),
            (
                "patient.identifier=a%7Cb&status:not=active",
                SearchRefusal::Parameter,
            ),
            ("patient.identifier:missing=true", SearchRefusal::Parameter),
            (
                "patient=Patient%2F1&patient.identifier=a%7Cb",
                SearchRefusal::Several,
            ),
            (
                "patient.identifier=a%7Cb&_format=xml",
                SearchRefusal::Format,
            ),
        ] {
            assert_eq!(
                SearchRequest::from_query(Some(query)),
                Err(refusal),
                "{query}"
            );
        }
    }

    #[test]
    fn the_patient_and_the_evaluated_parameters_are_read_and_paged() {
        let read = SearchRequest::from_query(Some(
            "patient=Patient%2Fface-1&status=active&authoredon=ge2026-10&_count=1",
        ))
        .unwrap();
        assert_eq!(
            read.subject(),
            &Subject::Patient("Patient/face-1".to_owned())
        );
        assert_eq!(
            read.page_query(1),
            "patient=Patient%2Fface-1&status=active&authoredon=ge2026-10&_count=1&-offset=1"
        );
        assert!(matches!(
            SearchRequest::from_query(Some("patient=Patient%2F1&authoredon=2026-13")),
            Err(SearchRefusal::Value(_))
        ));
    }

    #[test]
    fn no_debug_shows_the_identifier() {
        let read = SearchRequest::from_query(Some("patient.identifier=a%7Csynthetic-77q")).unwrap();
        assert!(!format!("{read:?}").contains("77q"));
    }
}
