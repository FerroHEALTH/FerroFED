// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The discharge report's stored query, under its reserved name, and the
//! report the gateway writes from one member's discharge composition through
//! the shipped HDR project, compiled against FerroBRIDGE's vendored ADL 2
//! discharge report template, held to `bundle-eu-hdr` over the HDR 1.0.0
//! package closure by FerroBRIDGE's validator.
#![expect(
    clippy::disallowed_types,
    reason = "a test reads the document it wrote as JSON"
)]

use std::error::Error;

use eehrxf::crosswalk::discharge::DISCHARGE;
use eehrxf::document::discharge::{
    HDR_BUNDLE, HDR_ENCOUNTER, MYHEALTHEU_HDR_BUNDLE, MYHEALTHEU_HDR_COMPOSITION,
};
use eehrxf::document::language::LanguageError;
use eehrxf::terminology::Terminology;
use eehrxf::terminology::translation::MYHEALTH_EU_CORE;
use ferrofed_eehrxf::discharge::{
    self, COMPOSITION, ELEMENT, MYHEALTH_EU_DISCHARGE, OTHER, SLUG, Served,
};
use ferrofed_eehrxf::discharge::{SAVED, VERSION};
use ferrofed_eehrxf::prescriptions::mapped::Template;
use ferrofed_eehrxf::report::{Delivered, ServedError, Transcoding};
use ferrofed_eehrxf::reserved::{self, NAMESPACE};
use ferrofed_eehrxf::section_query::{self, ISSUER, PATIENT};
use ferrofed_identity::role::header::{PatientHeader, PersonName};
use ferrofed_testkit::discharge as fixture;
use ferrofed_testkit::eps::transcoding::{CATEGORY, DIAGNOSIS, ICD_10, SNOMED};
use ferrofed_testkit::fhir_packages;
use openehr_query::parser;

use crate::conforming;
use serde_json::Value;
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, ResponseTemplate};

type TestResult = Result<(), Box<dyn Error>>;

/// The version id of the synthetic composition.
const UID: &str = "5b0c3f7e-0000-4000-8000-00000000d101::cdr-a.example.org::1";

#[test]
fn the_query_parses_back_to_the_tree_it_was_printed_from() -> TestResult {
    assert_eq!(
        section_query::described(section_query::composed(COMPOSITION)),
        parser::parse_str(&discharge::aql())?
    );
    Ok(())
}

#[test]
fn the_query_selects_compositions_of_the_transfer_summary_by_parameter_alone() {
    let aql = discharge::aql();
    assert!(
        aql.contains(&format!("COMPOSITION c[{COMPOSITION}]")),
        "{aql}"
    );
    assert!(aql.contains(&format!("${PATIENT}")), "{aql}");
    assert!(aql.contains(&format!("${ISSUER}")), "{aql}");
    assert!(!aql.contains('\''), "no literal: {aql}");
    assert!(aql.starts_with("SELECT DISTINCT"), "{aql}");
}

#[test]
fn the_template_specialises_the_queried_composition_archetype() -> TestResult {
    let template = std::fs::read_to_string(fixture::template_path())?;
    assert!(
        template.contains(&format!("specialize\n    {COMPOSITION}\n")),
        "the template specialises {COMPOSITION}"
    );
    Ok(())
}

#[test]
fn the_query_sits_under_its_reserved_name_at_the_immutable_version() -> TestResult {
    let definition = discharge::definition()?;
    assert_eq!(
        format!("{NAMESPACE}::{SLUG}"),
        definition.name().to_string()
    );
    assert!(reserved::reserves(definition.name()));
    assert_eq!(VERSION, definition.version());
    assert_eq!(SAVED, definition.saved());
    assert_eq!(discharge::aql(), definition.aql());
    assert!(
        reserved::definitions()?.contains(&definition),
        "the registry holds it"
    );
    Ok(())
}

#[tokio::test]
async fn the_query_feeds_a_row_of_the_discharge_report_crosswalk() {
    assert!(DISCHARGE.row(ELEMENT).is_some(), "{ELEMENT}");
}

/// The shipped HDR project compiled against the vendored template.
fn served() -> Result<Served, Box<dyn Error>> {
    let written = fixture::template()?;
    Ok(Served::compile(Template::Adl2 {
        template: &written.template,
        archetypes: &written.archetypes,
    })?)
}

/// The synthetic family name the identity binding holds.
const FAMILY: &str = "SENTINEL-FAMILY-d1h7";

/// The synthetic birth date the identity binding holds.
const BIRTH_DATE: &str = "1970-01-01";

/// The `data-absent-reason` extension.
const DATA_ABSENT_REASON: &str = "http://hl7.org/fhir/StructureDefinition/data-absent-reason";

/// The header the identity binding holds of the synthetic patient: a family
/// name and a birth date.
fn header() -> PatientHeader {
    PatientHeader {
        names: vec![PersonName {
            family: Some(FAMILY.to_owned()),
            ..PersonName::default()
        }],
        birth_date: Some(BIRTH_DATE.to_owned()),
        ..PatientHeader::default()
    }
}

/// The document the gateway writes from the synthetic composition, as JSON.
async fn written() -> Result<Value, Box<dyn Error>> {
    written_with(&header()).await
}

/// The document the gateway writes from the synthetic composition about the
/// patient the identity binding describes with `header`, as JSON.
async fn written_with(header: &PatientHeader) -> Result<Value, Box<dyn Error>> {
    let (_server, terminology) = conforming::language_terminology().await?;
    let bundle = conforming::written(
        &served()?,
        (
            &fixture::composition(UID),
            "urn:uuid:5b0c3f7e-0000-4000-8000-00000000d101",
        ),
        header,
        &terminology,
    )
    .await?;
    Ok(serde_json::to_value(&bundle)?)
}

/// The resources of `bundle` of the type `kind`.
fn of_type<'a>(bundle: &'a Value, kind: &str) -> Vec<&'a Value> {
    bundle["entry"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| &entry["resource"])
        .filter(|resource| resource["resourceType"] == kind)
        .collect()
}

#[tokio::test]
async fn a_discharge_composition_is_written_as_a_hospital_discharge_report() -> TestResult {
    let bundle = written().await?;
    assert_eq!(bundle["meta"]["profile"][0], MYHEALTHEU_HDR_BUNDLE);
    assert_eq!(bundle["type"], "document");
    assert_eq!(bundle["language"], "nl-NL");
    let [composition] = of_type(&bundle, "Composition")[..] else {
        return Err("one Composition".into());
    };
    assert_eq!(
        composition["meta"]["profile"][0],
        MYHEALTHEU_HDR_COMPOSITION
    );
    assert_eq!(composition["language"], "nl-NL");
    let authors = composition["author"].as_array().ok_or("the authors")?;
    assert_eq!(authors.len(), 1, "{authors:?}");
    let author = authors[0]["reference"]
        .as_str()
        .ok_or("the author's reference")?;
    assert!(
        author.contains("/Practitioner/"),
        "the record's composer, never the gateway: {author}"
    );
    assert_eq!(composition["type"]["coding"][0]["code"], "34105-7");
    let [encounter] = of_type(&bundle, "Encounter")[..] else {
        return Err("one Encounter".into());
    };
    assert_eq!(encounter["meta"]["profile"][0], HDR_ENCOUNTER);
    assert_eq!(encounter["period"]["start"], fixture::ADMITTED);
    assert_eq!(encounter["period"]["end"], fixture::DISCHARGED);
    let codes: Vec<&str> = composition["section"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|section| section["code"]["coding"][0]["code"].as_str())
        .collect();
    for code in ["8648-8", "11535-2", "10185-7", "75311-1"] {
        assert!(codes.contains(&code), "{code} in {codes:?}");
    }
    let condition = of_type(&bundle, "Condition");
    assert_eq!(condition.len(), 1);
    assert_eq!(
        condition[0]["code"]["coding"][0]["code"],
        fixture::DIAGNOSIS
    );
    assert_eq!(of_type(&bundle, "Procedure").len(), 1);
    assert_eq!(of_type(&bundle, "MedicationRequest").len(), 1);
    Ok(())
}

#[tokio::test]
async fn the_patient_is_named_by_identifier_and_header_and_the_member_by_provenance() -> TestResult
{
    let bundle = written().await?;
    let [patient] = of_type(&bundle, "Patient")[..] else {
        return Err("one Patient".into());
    };
    assert_eq!(patient["identifier"][0]["value"], "synthetic-patient-0001");
    assert_eq!(patient["name"][0]["family"], FAMILY, "{patient}");
    assert_eq!(patient["birthDate"], BIRTH_DATE, "{patient}");
    let [provenance] = of_type(&bundle, "Provenance")
        .into_iter()
        .filter(|provenance| provenance["agent"][0]["who"]["reference"].is_string())
        .filter(|provenance| {
            provenance["target"]
                .as_array()
                .is_some_and(|targets| targets.len() == 3)
        })
        .collect::<Vec<_>>()[..]
    else {
        return Err("one Provenance naming the member for the three entries".into());
    };
    let member = provenance["agent"][0]["who"]["reference"]
        .as_str()
        .ok_or("the member's reference")?;
    assert!(
        of_type(&bundle, "Organization")
            .iter()
            .any(|organization| organization["name"] == "Synthetic member"
                && member.ends_with(organization["id"].as_str().unwrap_or("-"))),
        "{member}"
    );
    let custodian = conforming::custodian(&bundle)?;
    assert_eq!(
        custodian["name"],
        conforming::MEMBER,
        "documents.html §3.3.1: the Composition references the member as its custodian: {custodian}"
    );
    assert!(member.ends_with(custodian["id"].as_str().unwrap_or("-")));
    Ok(())
}

#[tokio::test]
async fn a_name_and_birth_date_the_binding_does_not_hold_are_written_absent() -> TestResult {
    let bundle = written_with(&PatientHeader::default()).await?;
    let [patient] = of_type(&bundle, "Patient")[..] else {
        return Err("one Patient".into());
    };
    let [name] = patient["name"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
    else {
        return Err(format!("one name: {patient}").into());
    };
    assert_eq!(name["extension"][0]["url"], DATA_ABSENT_REASON, "{patient}");
    assert_eq!(name["extension"][0]["valueCode"], "unknown", "{patient}");
    assert!(name.get("family").is_none(), "nothing filled in: {patient}");
    assert!(
        patient.get("birthDate").is_none(),
        "nothing filled in: {patient}"
    );
    assert_eq!(
        patient["_birthDate"]["extension"][0]["url"], DATA_ABSENT_REASON,
        "{patient}"
    );
    Ok(())
}

/// Every error FerroBRIDGE's validator finds in `document` against
/// `bundle-eu-hdr`, over the HDR 1.0.0 package and its dependency closure.
async fn breaks(document: &Value) -> Result<Vec<String>, Box<dyn Error>> {
    conforming::breaks(
        &document.to_string(),
        HDR_BUNDLE,
        (fixture::package(), fhir_packages::discharge_dependencies()?),
    )
    .await
}

#[tokio::test]
async fn a_written_discharge_report_conforms_to_bundle_eu_hdr() -> TestResult {
    let report = written().await?;
    let breaks = breaks(&report).await?;
    assert!(breaks.is_empty(), "{breaks:#?}");
    Ok(())
}

// NOTE: MyHealth@EU HDR 9.2.0 (build of 2026-12-04) binds Procedure.code required to
// eHDSIProcedureWithExceptions, so the report the lane validates is the one transcoded for it.
#[tokio::test]
async fn a_report_transcoded_for_myhealth_eu_conforms_to_bundle_eu_hdr_and_is_emitted() -> TestResult
{
    let (_server, terminology) = conforming::transcoding_terminology().await?;
    let delivered = procedure_transcoded(&terminology).await??;
    let report = serde_json::to_value(&delivered.bundle)?;
    let breaks = breaks(&report).await?;
    assert!(breaks.is_empty(), "{breaks:#?}");
    ferrofed_testkit::emit::document(
        ferrofed_testkit::emit::Lane::Discharge,
        "ferrofed-eehrxf-discharge-report",
        &serde_json::to_string(&report)?,
    )?;
    Ok(())
}

/// The synthetic SNOMED CT translation the stub's `ConceptMap/$translate`
/// answers for [`fixture::PROCEDURE`]: a code made up for the test, held by
/// no SNOMED CT release.
const TRANSLATED: (&str, &str) = ("SYNTHETIC-SCT-PROCEDURE-0001", "Synthetic procedure");

/// The synthetic procedure's code system, as the fixture records it.
const PROCEDURES: &str = "http://example.org/fhir/CodeSystem/ferrofed-procedures";

/// What `served` writes from the synthetic composition, transcoded for
/// MyHealth@EU's discharge report bindings through `terminology`.
async fn procedure_transcoded(
    terminology: &Terminology,
) -> Result<Result<Delivered, ServedError>, Box<dyn Error>> {
    Ok(conforming::delivered(
        &served()?,
        (
            &fixture::composition(UID),
            "urn:uuid:5b0c3f7e-0000-4000-8000-00000000d101",
        ),
        (&header(), &[]),
        (terminology, &MYHEALTH_EU_DISCHARGE),
    )
    .await)
}

/// The codings of each `Procedure.code` in `bundle`, as system and code.
fn procedure_codes(bundle: &Value) -> Vec<Vec<(String, String)>> {
    of_type(bundle, "Procedure")
        .into_iter()
        .map(|procedure| {
            procedure
                .pointer("/code/coding")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|coding| {
                    Some((
                        coding.get("system")?.as_str()?.to_owned(),
                        coding.get("code")?.as_str()?.to_owned(),
                    ))
                })
                .collect()
        })
        .collect()
}

// NOTE: Implementing Regulation (EU) 2026/2083 Art 3(4) gives the mapping to the Member State, which
// the gateway asks of the terminology server's ConceptMap/$translate, never a value map of its own.
#[tokio::test]
async fn under_myhealth_eu_transcoding_a_procedure_gains_its_snomed_translation() -> TestResult {
    let (server, terminology) = conforming::transcoding_terminology().await?;
    Mock::given(method("POST"))
        .and(path("/fhir/ConceptMap/$translate"))
        .and(body_string_contains(fixture::PROCEDURE))
        .and(body_string_contains(SNOMED))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            format!(
                r#"{{"resourceType":"Parameters","parameter":[{{"name":"result","valueBoolean":true}},{{"name":"match","part":[{{"name":"equivalence","valueCode":"equivalent"}},{{"name":"concept","valueCoding":{{"system":"{SNOMED}","code":"{}","display":"{}"}}}}]}}]}}"#,
                TRANSLATED.0, TRANSLATED.1
            ),
            "application/fhir+json",
        ))
        .with_priority(1)
        .mount(&server)
        .await;
    let delivered = procedure_transcoded(&terminology).await??;
    assert!(delivered.unbound.is_empty(), "{:?}", delivered.unbound);
    let codes = procedure_codes(&serde_json::to_value(&delivered.bundle)?);
    assert_eq!(1, codes.len(), "one procedure: {codes:?}");
    for codings in &codes {
        assert_eq!(
            vec![
                (PROCEDURES.to_owned(), fixture::PROCEDURE.to_owned()),
                (SNOMED.to_owned(), TRANSLATED.0.to_owned()),
            ],
            *codings,
            "the recorded coding, then the server's SNOMED CT translation, and no exceptional value"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_procedure_no_translation_reaches_keeps_its_code_beside_the_other_null_flavor()
-> TestResult {
    let (_server, terminology) = conforming::transcoding_terminology().await?;
    let delivered = procedure_transcoded(&terminology).await??;
    let locations: Vec<&str> = delivered
        .unbound
        .iter()
        .map(|unbound| unbound.location.as_str())
        .collect();
    assert!(
        !locations.is_empty()
            && locations
                .iter()
                .all(|location| location.starts_with("Procedure.code")),
        "the procedure is listed unbound: {locations:?}"
    );
    let codes = procedure_codes(&serde_json::to_value(&delivered.bundle)?);
    assert_eq!(1, codes.len(), "one procedure: {codes:?}");
    for codings in &codes {
        assert_eq!(
            vec![
                (PROCEDURES.to_owned(), fixture::PROCEDURE.to_owned()),
                (OTHER.0.to_owned(), OTHER.1.to_owned()),
            ],
            *codings,
            "the recorded coding kept, and the exceptional value beside it"
        );
    }
    Ok(())
}

#[tokio::test]
async fn without_myhealth_eu_transcoding_a_procedure_is_written_as_recorded() -> TestResult {
    let codes = procedure_codes(&written().await?);
    assert_eq!(
        vec![vec![(PROCEDURES.to_owned(), fixture::PROCEDURE.to_owned())]],
        codes
    );
    Ok(())
}

#[tokio::test]
async fn a_report_of_a_patient_the_binding_holds_nothing_of_conforms_to_bundle_eu_hdr() -> TestResult
{
    let breaks = breaks(&written_with(&PatientHeader::default()).await?).await?;
    assert!(breaks.is_empty(), "{breaks:#?}");
    Ok(())
}

/// The codings of each `Condition.code` in `bundle`, as system and code.
fn condition_codes(bundle: &Value) -> Vec<Vec<(String, String)>> {
    of_type(bundle, "Condition")
        .into_iter()
        .map(|condition| {
            condition
                .pointer("/code/coding")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|coding| {
                    Some((
                        coding.get("system")?.as_str()?.to_owned(),
                        coding.get("code")?.as_str()?.to_owned(),
                    ))
                })
                .collect()
        })
        .collect()
}

/// What `served` writes from the synthetic composition with its diagnosis
/// coded in SNOMED CT, transcoded for MyHealth@EU through `terminology`.
async fn transcoded(
    terminology: &Terminology,
) -> Result<Result<Delivered, ServedError>, Box<dyn Error>> {
    Ok(conforming::delivered(
        &served()?,
        (
            &fixture::snomed_composition(UID),
            "urn:uuid:5b0c3f7e-0000-4000-8000-00000000d101",
        ),
        (&header(), &[]),
        (terminology, &MYHEALTH_EU_CORE),
    )
    .await)
}

/// The Dutch designation the stub holds for [`CATEGORY`].
const DUTCH: &str = "Astma, niet gespecificeerd";

// NOTE: Implementing Regulation (EU) 2026/2083 Art 3(5) gives the translation of codes to the Member
// State; FHIR R4 CodeSystem $lookup answers a designation in the displayLanguage asked for.
#[tokio::test]
async fn a_coding_a_translation_adds_carries_the_designation_in_the_requested_language()
-> TestResult {
    let (server, terminology) = conforming::transcoding_terminology().await?;
    Mock::given(path("/fhir/CodeSystem/$lookup"))
        .and(body_string_contains(CATEGORY))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            format!(
                r#"{{"resourceType":"Parameters","parameter":[{{"name":"name","valueString":"ICD-10"}},{{"name":"display","valueString":"Asthma, unspecified"}},{{"name":"designation","part":[{{"name":"language","valueCode":"nl"}},{{"name":"value","valueString":"{DUTCH}"}}]}}]}}"#
            ),
            "application/fhir+json",
        ))
        .with_priority(1)
        .mount(&server)
        .await;
    let delivered = conforming::transcoded(
        &served()?,
        (
            &fixture::snomed_composition(UID),
            "urn:uuid:5b0c3f7e-0000-4000-8000-00000000d101",
        ),
        (&header(), &[]),
        Transcoding {
            terminology: &terminology,
            bindings: &MYHEALTH_EU_CORE,
            designations: Some("nl"),
        },
    )
    .await?;
    let bundle = serde_json::to_string(&delivered.bundle)?;
    assert!(
        bundle.contains(DUTCH),
        "the ICD-10 coding the translation adds carries its Dutch designation: {bundle}"
    );
    Ok(())
}

// NOTE: MyHealth@EU HDR 9.2.0 condition-hdr-myhealtheu binds Condition.code required to
// eHDSIProblemWithExceptions; Implementing Regulation (EU) 2026/2083 Art 3(4) gives the mapping to the Member State.
#[tokio::test]
async fn under_myhealth_eu_transcoding_a_snomed_diagnosis_gains_its_icd_10_category() -> TestResult
{
    let (_server, terminology) = conforming::transcoding_terminology().await?;
    let delivered = transcoded(&terminology).await??;
    assert!(delivered.unbound.is_empty(), "{:?}", delivered.unbound);
    let bundle = serde_json::to_value(&delivered.bundle)?;
    let codes = condition_codes(&bundle);
    assert_eq!(1, codes.len(), "one diagnosis: {codes:?}");
    for codings in &codes {
        assert_eq!(
            Some(&(ICD_10.to_owned(), CATEGORY.to_owned())),
            codings.last(),
            "the ICD-10 category after the recorded coding: {codings:?}"
        );
        assert!(
            codings
                .iter()
                .any(|coding| coding == &(SNOMED.to_owned(), DIAGNOSIS.0.to_owned())),
            "the recorded SNOMED CT coding stays: {codings:?}"
        );
    }
    let breaks = breaks(&bundle).await?;
    assert!(breaks.is_empty(), "{breaks:#?}");
    Ok(())
}

#[tokio::test]
async fn a_diagnosis_no_translation_reaches_is_kept_as_recorded_and_listed_unbound() -> TestResult {
    let (server, terminology) = conforming::language_terminology().await?;
    Mock::given(method("POST"))
        .and(path("/fhir/ConceptMap/$translate"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            r#"{"resourceType":"Parameters","parameter":[{"name":"result","valueBoolean":false}]}"#,
            "application/fhir+json",
        ))
        .mount(&server)
        .await;
    let delivered = transcoded(&terminology).await??;
    let locations: Vec<&str> = delivered
        .unbound
        .iter()
        .map(|unbound| unbound.location.as_str())
        .collect();
    assert_eq!(1, locations.len(), "{locations:?}");
    assert!(
        locations
            .iter()
            .all(|location| location.starts_with("Condition.code")),
        "{locations:?}"
    );
    for codings in condition_codes(&serde_json::to_value(&delivered.bundle)?) {
        assert!(
            codings.iter().all(|(system, _)| system != ICD_10),
            "no ICD-10 coding is invented: {codings:?}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_terminology_server_that_refuses_a_translation_refuses_the_report() -> TestResult {
    let (server, terminology) = conforming::language_terminology().await?;
    Mock::given(method("POST"))
        .and(path("/fhir/ConceptMap/$translate"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;
    let answer = transcoded(&terminology).await?;
    assert!(
        matches!(answer, Err(ServedError::Translation(_))),
        "{answer:?}"
    );
    Ok(())
}

/// What `served` answers for `composition`, asking `terminology`.
async fn refused(
    composition: &str,
    terminology: &Terminology,
) -> Result<Result<fhir_types::r4::bundle::Bundle, ServedError>, Box<dyn Error>> {
    Ok(conforming::attested(
        &served()?,
        (composition, "urn:uuid:5b0c3f7e-0000-4000-8000-00000000d102"),
        (&header(), &[]),
        terminology,
    )
    .await)
}

#[tokio::test]
async fn a_composition_with_no_language_is_refused() -> TestResult {
    let composition = fixture::composition(UID).replace(r#""language": { "_type": "CODE_PHRASE", "terminology_id": { "_type": "TERMINOLOGY_ID", "value": "ISO_639-1" }, "code_string": "nl" },
  "territory""#, r#""territory""#);
    let (_server, terminology) = conforming::language_terminology().await?;
    let answer = refused(&composition, &terminology).await?;
    assert!(
        matches!(
            answer,
            Err(ServedError::Language(LanguageError::Unrecorded {
                attribute: "language"
            }))
        ),
        "{answer:?}"
    );
    Ok(())
}

// NOTE: composition-hdr-myhealtheu binds Composition.language required to eHDSILanguage, which holds no en-NL.
#[tokio::test]
async fn a_language_ehdsi_language_does_not_hold_is_refused() -> TestResult {
    let composition = fixture::composition(UID).replace(
        r#""value": "ISO_639-1" }, "code_string": "nl" }"#,
        r#""value": "ISO_639-1" }, "code_string": "en" }"#,
    );
    let (_server, terminology) = conforming::language_terminology().await?;
    let answer = refused(&composition, &terminology).await?;
    assert!(
        matches!(answer, Err(ServedError::Language(LanguageError::Unheld { ref tag, .. })) if tag == "en-NL"),
        "{answer:?}"
    );
    Ok(())
}

#[tokio::test]
async fn no_terminology_server_refuses_the_report() -> TestResult {
    let answer = refused(&fixture::composition(UID), &Terminology::none()).await?;
    assert!(
        matches!(
            answer,
            Err(ServedError::Language(LanguageError::Terminology { .. }))
        ),
        "{answer:?}"
    );
    Ok(())
}

// NOTE: hazard I-19 of the clinical safety risk file: an element of an entry the HDR mapping does not
// carry is named in the report by its openEHR path, never by its value.
#[tokio::test]
async fn an_element_the_mapping_leaves_out_is_named_in_the_report_by_path() -> TestResult {
    let bundle = written().await?;
    let [composition] = of_type(&bundle, "Composition")[..] else {
        return Err("one Composition".into());
    };
    let course = composition
        .get("section")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|section| {
            section
                .pointer("/code/coding/0/code")
                .and_then(Value::as_str)
                == Some("8648-8")
        })
        .and_then(|section| section.pointer("/text/div"))
        .and_then(Value::as_str)
        .ok_or("the hospital course narrative")?;
    assert!(
        course.contains("could not be carried into this report")
            && course.contains("activities[at0001]/timing"),
        "a discharge medicine's timing is named by its openEHR path: {course}"
    );
    Ok(())
}
