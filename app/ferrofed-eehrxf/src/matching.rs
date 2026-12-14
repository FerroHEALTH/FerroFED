// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The demographic identification of the FHIR face: `POST
//! {fhir-base}/Patient/$match` with the input of the IHE PDQm Patient
//! Demographics Match (ITI-119, §2:3.119.4.1.2).
//!
//! The body is a `Parameters` resource of the PDQm Match Input Parameters
//! profile: the Patient to match in `resource`, `onlyCertainMatches` set to
//! `true`, and `count` optionally. The face answers one certain person or
//! none and never a choice among several (Cases 3 to 5 of §2:3.119.4.1.3),
//! so a request that does not set `onlyCertainMatches` is refused rather than
//! answered as Case 1 or 2 would. The Patient names the person by the
//! demographics the PDQm Patient Profile for `$match` Input takes and the
//! attributes of an EU digital identity wallet's person identification data
//! (EUDI PID Rulebook §2.2): `identifier`, one `name` with `family` and
//! `given`, `birthDate`, `gender`, and the core FHIR R4 extensions
//! `patient-birthPlace` and `patient-nationality`. Any other element is
//! refused by name, so nothing the caller sent is dropped unasked.

use ferrofed_identity::role::person::{BirthPlace, Gender, Person};
use fhir_types::r4::bundle::Bundle;
use fhir_types::r4::extension::{Extension, ExtensionValue};
use fhir_types::r4::operation_outcome::OperationOutcome;
use fhir_types::r4::parameters::{Parameters, ParametersParameterValue};
use fhir_types::r4::patient::Patient;
use fhir_types::r4::resource::Resource;
use secrecy::SecretString;

/// The canonical URL of the PDQm `$match` operation.
pub const MATCH_OPERATION: &str = "https://profiles.ihe.net/ITI/PDQm/OperationDefinition/PDQmMatch";

/// The core FHIR R4 extension holding the place of birth.
pub const BIRTH_PLACE: &str = "http://hl7.org/fhir/StructureDefinition/patient-birthPlace";

/// The core FHIR R4 extension holding a nationality.
pub const NATIONALITY: &str = "http://hl7.org/fhir/StructureDefinition/patient-nationality";

/// The code system of ISO 3166 country codes (FHIR R4 terminologies).
const ISO_3166: &str = "urn:iso:std:iso:3166";

/// The core FHIR R4 extension that grades a match on `Bundle.entry.search`.
pub const MATCH_GRADE: &str = "http://hl7.org/fhir/StructureDefinition/match-grade";

/// Returns the `searchset` of a demographic identification.
///
/// Each of `matches` is graded `certain`, with the demographics service's
/// `score` when it gave one (§2:3.119.4.1.3 Case 3), and the `outcomes` say
/// what the lookup misses.
#[must_use]
pub fn certain(
    matches: Vec<(String, Patient)>,
    outcomes: Vec<(String, OperationOutcome)>,
    score: Option<f64>,
) -> Bundle {
    let mut bundle = crate::lookup::searchset(matches, outcomes);
    for search in bundle
        .entry
        .iter_mut()
        .filter_map(|entry| entry.search.as_mut())
        .filter(|search| {
            search.mode.as_ref().and_then(|mode| mode.value.as_deref()) == Some("match")
        })
    {
        search.score = score.map(|score| score.to_string().into());
        search.extension.push(Extension {
            url: MATCH_GRADE.to_owned(),
            value: Some(ExtensionValue::Code("certain".into())),
            ..Extension::default()
        });
    }
    bundle
}

/// The extension that declares how the face identifies a patient.
///
/// It sits on the capability statement's `Patient` resource. No
/// specification governs it: FHIR R4 has no element that names the
/// identifier systems a server resolves, so it is our own design.
pub const IDENTIFICATION: &str =
    "https://ferrofed.eu/fhir/StructureDefinition/patient-identification";

/// The elements of the input Patient `$match` reads, by the names the
/// identification extension declares them under.
const ATTRIBUTES: [&str; 7] = [
    "identifier",
    "family",
    "given",
    "birthDate",
    "gender",
    "birthPlace",
    "nationality",
];

/// How a deployment identifies a patient on the face: the identifier
/// systems its identity bindings name a patient identifier in, and whether
/// its demographics service finds a person by demographics.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Identification {
    /// The identifier systems, each once.
    pub systems: Vec<String>,
    /// Whether `Patient/$match` is served.
    pub matches: bool,
}

impl Identification {
    /// The extension that declares this identification, or `None` when it
    /// declares nothing.
    ///
    /// It holds a `system` part, `valueUri`, for each identifier system,
    /// and, when `$match` is served, an `attribute` part, `valueCode`, for
    /// each element of the input Patient it reads.
    #[must_use]
    pub fn extension(&self) -> Option<Extension> {
        let part = |url: &str, value: ExtensionValue| Extension {
            url: url.to_owned(),
            value: Some(value),
            ..Extension::default()
        };
        let mut parts: Vec<Extension> = self
            .systems
            .iter()
            .map(|system| part("system", ExtensionValue::Uri(system.as_str().into())))
            .collect();
        if self.matches {
            parts.extend(
                ATTRIBUTES
                    .iter()
                    .map(|name| part("attribute", ExtensionValue::Code((*name).into()))),
            );
        }
        (!parts.is_empty()).then(|| Extension {
            url: IDENTIFICATION.to_owned(),
            extension: parts,
            ..Extension::default()
        })
    }
}

/// The person a demographic identification names.
#[derive(Debug)]
pub struct MatchRequest {
    person: Person,
}

impl MatchRequest {
    /// The person to identify.
    #[must_use]
    pub fn person(&self) -> &Person {
        &self.person
    }

    /// Reads the request from `body`, a `Parameters` resource.
    ///
    /// # Errors
    ///
    /// The [`MatchRefusal`] the request is answered with.
    pub fn from_body(body: &[u8]) -> Result<Self, MatchRefusal> {
        let parameters: Parameters =
            serde_json::from_slice(body).map_err(|_quoted| MatchRefusal::Body)?;
        let mut patient = None;
        let mut certain = false;
        for parameter in parameters.parameter {
            match parameter.name.value.as_deref().unwrap_or_default() {
                "resource" => match parameter.resource {
                    Some(Resource::Patient(read)) if patient.is_none() => patient = Some(*read),
                    _ => return Err(MatchRefusal::Resource),
                },
                "onlyCertainMatches" => match parameter.value {
                    Some(ParametersParameterValue::Boolean(flag)) => {
                        certain = flag.value == Some(true);
                    }
                    _ => return Err(MatchRefusal::Uncertain),
                },
                "count" => match parameter.value {
                    Some(ParametersParameterValue::Integer(count))
                        if count.value.is_some_and(|count| count >= 1) => {}
                    _ => return Err(MatchRefusal::Count),
                },
                _ => return Err(MatchRefusal::Parameter),
            }
        }
        if !certain {
            return Err(MatchRefusal::Uncertain);
        }
        let patient = patient.ok_or(MatchRefusal::Resource)?;
        let person = person_of(&patient)?;
        if !person.names_anything() {
            return Err(MatchRefusal::Nothing);
        }
        Ok(Self { person })
    }
}

/// Why a demographic identification is refused, naming no value it carries.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum MatchRefusal {
    /// The body is no `Parameters` resource.
    #[error(
        "Patient/$match takes a Parameters resource of the PDQm Match Input Parameters profile"
    )]
    Body,
    /// The `resource` parameter is missing, repeated or no `Patient`.
    #[error("Patient/$match takes one Patient in the resource parameter")]
    Resource,
    /// `onlyCertainMatches` is not set to `true`.
    #[error(
        "Patient/$match answers one certain person or none and never a choice among several, so onlyCertainMatches is set to true"
    )]
    Uncertain,
    /// `count` is not a positive integer.
    #[error("count is a positive integer")]
    Count,
    /// The body carries a parameter the operation does not take.
    #[error("Patient/$match takes resource, onlyCertainMatches and count alone")]
    Parameter,
    /// The Patient carries an element the face does not read: its name.
    #[error(
        "the input Patient takes identifier, one name, birthDate, gender and the patient-birthPlace and patient-nationality extensions alone, and carries {0}"
    )]
    Element(String),
    /// The Patient carries more than one `name`.
    #[error("the input Patient takes one name")]
    Names,
    /// An identifier has no system or no value.
    #[error("each identifier of the input Patient names its system and its value")]
    Identifier,
    /// The gender is no FHIR R4 `administrative-gender` code.
    #[error("gender is an administrative-gender code: male, female, other or unknown")]
    Gender,
    /// A nationality names no ISO 3166 country code.
    #[error("a patient-nationality extension names an ISO 3166 country code in its code part")]
    Nationality,
    /// The birth place is no `Address`.
    #[error("the patient-birthPlace extension holds an Address")]
    BirthPlace,
    /// The Patient names the person by nothing a service can match on.
    #[error("the input Patient names the person by at least one identifier or demographic")]
    Nothing,
}

/// The person `patient` names.
fn person_of(patient: &Patient) -> Result<Person, MatchRefusal> {
    let rest = Patient {
        id: None,
        meta: None,
        identifier: Vec::new(),
        name: Vec::new(),
        birth_date: None,
        gender: None,
        extension: Vec::new(),
        ..patient.clone()
    };
    if rest != Patient::default() {
        return Err(MatchRefusal::Element(String::from(
            "an element other than these",
        )));
    }
    let mut person = Person::default();
    for identifier in &patient.identifier {
        let system = identifier
            .system
            .as_ref()
            .and_then(|system| system.value.clone());
        let value = identifier
            .value
            .as_ref()
            .and_then(|value| value.value.clone());
        match (system, value) {
            (Some(system), Some(value)) if !system.is_empty() && !value.is_empty() => {
                person.identifiers.push((system, SecretString::from(value)));
            }
            _ => return Err(MatchRefusal::Identifier),
        }
    }
    match patient.name.as_slice() {
        [] => {}
        [name] => {
            person.family = name
                .family
                .as_ref()
                .and_then(|family| family.value.clone())
                .filter(|family| !family.is_empty())
                .map(SecretString::from);
            person.given = name
                .given
                .iter()
                .filter_map(|given| given.value.clone())
                .filter(|given| !given.is_empty())
                .map(SecretString::from)
                .collect();
        }
        _ => return Err(MatchRefusal::Names),
    }
    person.birth_date = patient
        .birth_date
        .as_ref()
        .and_then(|date| date.value.clone())
        .map(SecretString::from);
    if let Some(code) = patient
        .gender
        .as_ref()
        .and_then(|gender| gender.value.as_deref())
    {
        person.gender = Some(Gender::from_code(code).ok_or(MatchRefusal::Gender)?);
    }
    for extension in &patient.extension {
        match extension.url.as_str() {
            BIRTH_PLACE => person.birth_place = Some(birth_place(extension)?),
            NATIONALITY => person.nationalities.push(nationality(extension)?),
            other => return Err(MatchRefusal::Element(format!("the extension {other}"))),
        }
    }
    Ok(person)
}

/// The place of birth the `patient-birthPlace` extension `extension` holds.
fn birth_place(extension: &Extension) -> Result<BirthPlace, MatchRefusal> {
    let Some(ExtensionValue::Address(address)) = &extension.value else {
        return Err(MatchRefusal::BirthPlace);
    };
    let kept = |part: Option<String>| part.filter(|part| !part.is_empty());
    let place = BirthPlace {
        locality: kept(address.city.as_ref().and_then(|city| city.value.clone()))
            .map(SecretString::from),
        region: kept(address.state.as_ref().and_then(|state| state.value.clone()))
            .map(SecretString::from),
        country: kept(
            address
                .country
                .as_ref()
                .and_then(|country| country.value.clone()),
        ),
    };
    if place.locality.is_none() && place.region.is_none() && place.country.is_none() {
        return Err(MatchRefusal::BirthPlace);
    }
    Ok(place)
}

/// The ISO 3166 country code the `patient-nationality` extension
/// `extension` names in its `code` part.
fn nationality(extension: &Extension) -> Result<String, MatchRefusal> {
    extension
        .extension
        .iter()
        .filter(|part| part.url == "code")
        .find_map(|part| match &part.value {
            Some(ExtensionValue::CodeableConcept(concept)) => concept
                .coding
                .iter()
                .find(|coding| {
                    coding
                        .system
                        .as_ref()
                        .and_then(|system| system.value.as_deref())
                        == Some(ISO_3166)
                })
                .and_then(|coding| coding.code.as_ref().and_then(|code| code.value.clone())),
            _ => None,
        })
        .ok_or(MatchRefusal::Nationality)
}

#[cfg(test)]
mod tests {
    use secrecy::ExposeSecret;

    use super::{MatchRefusal, MatchRequest};

    /// A `Parameters` body holding `patient` with `onlyCertainMatches`
    /// set to `certain`.
    #[expect(
        clippy::disallowed_types,
        reason = "the test's fixtures and wire assertions are JSON"
    )]
    fn body(patient: &impl serde::Serialize, certain: bool) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "resourceType": "Parameters",
            "parameter": [
                {"name": "resource", "resource": patient},
                {"name": "onlyCertainMatches", "valueBoolean": certain},
                {"name": "count", "valueInteger": 1}
            ]
        }))
        .unwrap()
    }

    #[test]
    #[expect(
        clippy::disallowed_types,
        reason = "the test's fixtures and wire assertions are JSON"
    )]
    fn the_pid_attributes_name_the_person() {
        let patient = serde_json::json!({
            "resourceType": "Patient",
            "name": [{"family": "Synthetic", "given": ["Bea"]}],
            "birthDate": "1970-01-01",
            "gender": "female",
            "extension": [
                {"url": super::BIRTH_PLACE, "valueAddress": {"city": "Synthetic-town", "country": "NL"}},
                {"url": super::NATIONALITY, "extension": [{"url": "code", "valueCodeableConcept": {"coding": [{"system": "urn:iso:std:iso:3166", "code": "NL"}]}}]}
            ]
        });
        let read = MatchRequest::from_body(&body(&patient, true)).unwrap();
        let person = read.person();
        assert_eq!(
            Some("Synthetic"),
            person.family.as_ref().map(ExposeSecret::expose_secret)
        );
        assert_eq!(vec![String::from("NL")], person.nationalities);
        assert_eq!(
            Some("NL"),
            person
                .birth_place
                .as_ref()
                .and_then(|place| place.country.as_deref())
        );
        assert!(!format!("{read:?}").contains("Synthetic"));
    }

    #[test]
    #[expect(
        clippy::disallowed_types,
        reason = "the test's fixtures and wire assertions are JSON"
    )]
    fn every_other_form_is_refused() {
        let named =
            serde_json::json!({"resourceType": "Patient", "name": [{"family": "Synthetic"}]});
        for (sent, refusal) in [
            (body(&named, false), MatchRefusal::Uncertain),
            (serde_json::to_vec(&named).unwrap(), MatchRefusal::Body),
            (
                body(&serde_json::json!({"resourceType": "Patient"}), true),
                MatchRefusal::Nothing,
            ),
            (
                body(
                    &serde_json::json!({"resourceType": "Patient", "name": [{"family": "A"}, {"family": "B"}]}),
                    true,
                ),
                MatchRefusal::Names,
            ),
            (
                body(
                    &serde_json::json!({"resourceType": "Patient", "name": [{"family": "A"}], "address": [{"city": "X"}]}),
                    true,
                ),
                MatchRefusal::Element(String::from("an element other than these")),
            ),
            (
                body(
                    &serde_json::json!({"resourceType": "Patient", "name": [{"family": "A"}], "gender": "F"}),
                    true,
                ),
                MatchRefusal::Gender,
            ),
            (
                body(
                    &serde_json::json!({"resourceType": "Patient", "identifier": [{"value": "1"}]}),
                    true,
                ),
                MatchRefusal::Identifier,
            ),
        ] {
            assert_eq!(MatchRequest::from_body(&sent).unwrap_err(), refusal);
        }
    }

    #[test]
    #[expect(
        clippy::disallowed_types,
        reason = "the test's fixtures and wire assertions are JSON"
    )]
    fn a_refusal_names_no_value() {
        let patient = serde_json::json!({"resourceType": "Patient", "name": [{"family": "SYNTHETIC-4r"}], "telecom": [{"value": "SYNTHETIC-4r"}]});
        let refused = MatchRequest::from_body(&body(&patient, true)).unwrap_err();
        assert!(!refused.to_string().contains("SYNTHETIC-4r"), "{refused}");
    }

    #[test]
    fn a_certain_match_is_graded_and_scored_and_an_outcome_is_not() {
        let bundle = super::certain(
            vec![(
                String::from("urn:uuid:1"),
                fhir_types::r4::patient::Patient::default(),
            )],
            vec![(
                String::from("urn:uuid:2"),
                crate::lookup::unresolved("node-b-pub"),
            )],
            Some(1.0),
        );
        let json = serde_json::to_string(&bundle).unwrap();
        assert!(json.contains(r#""score":1"#), "{json}");
        assert!(json.contains(r#""valueCode":"certain""#), "{json}");
        assert_eq!(1, json.matches(super::MATCH_GRADE).count(), "{json}");
    }
}
