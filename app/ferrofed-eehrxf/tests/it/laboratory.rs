// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The laboratory report's stored query: the entry archetypes of the
//! vendored CKM laboratory test result template, in the shared section
//! query shape, under its reserved name, feeding a row of the laboratory
//! report crosswalk; and the report the gateway writes from one member's
//! composition, held to `Bundle-eu-lab` over the Laboratory Report 2.0.0
//! package closure by FerroBRIDGE's validator.

use std::collections::BTreeSet;
use std::error::Error;

use eehrxf::crosswalk::laboratory::LABORATORY;
use eehrxf::document::laboratory::LAB_BUNDLE;
use eehrxf::terminology::Terminology;
use eehrxf::terminology::translation::MYHEALTH_EU_LABORATORY;
use ferrofed_eehrxf::laboratory::{self, ARCHETYPES, ELEMENT, SLUG, Served};
use ferrofed_eehrxf::laboratory::{SAVED, VERSION};
use ferrofed_eehrxf::prescriptions::mapped::Template;
use ferrofed_eehrxf::report::ServedError;
use ferrofed_eehrxf::reserved::{self, NAMESPACE};
use ferrofed_eehrxf::section_query::{ISSUER, PATIENT};
use ferrofed_identity::role::header::{PatientHeader, PersonName};
use ferrofed_testkit::{fhir_packages, laboratory as fixture};
use fhir_types::r4::bundle::Bundle;
use openehr_query::parser;

use crate::conforming;

type TestResult = Result<(), Box<dyn Error>>;

/// The template source, vendored by `scripts/vendor/openehr-ckm.sh`.
const TEMPLATE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/specs/openehr-ckm-laboratory/generic-lab-test-result.oet"
);

/// The CKM record of the template.
const RECORD: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/specs/openehr-ckm-laboratory/generic-lab-test-result.ckm.xml"
);

/// The RM classes of the entries a composition holds.
const ENTRIES: [&str; 5] = [
    "OBSERVATION",
    "EVALUATION",
    "INSTRUCTION",
    "ACTION",
    "ADMIN_ENTRY",
];

/// Every entry archetype the template names.
fn template_entries() -> Result<BTreeSet<String>, Box<dyn Error>> {
    let text = std::fs::read_to_string(TEMPLATE)?;
    let mut entries = BTreeSet::new();
    for item in text.split("archetype_id=\"").skip(1) {
        let id = item.split('"').next().ok_or("an unterminated id")?;
        let class = id
            .strip_prefix("openEHR-EHR-")
            .and_then(|rest| rest.split('.').next())
            .ok_or("an archetype id outside openEHR-EHR")?;
        if ENTRIES.contains(&class) {
            entries.insert(id.to_owned());
        }
    }
    Ok(entries)
}

#[test]
fn the_vendored_template_is_ckm_1013_26_408_at_asset_version_3_in_draft() -> TestResult {
    let record = std::fs::read_to_string(RECORD)?;
    assert!(record.contains("<cid>1013.26.408</cid>"), "{record}");
    assert!(record.contains("<status>DRAFT</status>"), "{record}");
    assert!(
        record.contains("<versionAsset>3</versionAsset>"),
        "{record}"
    );
    Ok(())
}

#[test]
fn the_query_names_every_entry_archetype_of_the_template_and_no_other() -> TestResult {
    let named: BTreeSet<String> = ARCHETYPES
        .iter()
        .map(|archetype| archetype.id.to_owned())
        .collect();
    assert_eq!(template_entries()?, named);
    for archetype in ARCHETYPES {
        assert!(
            archetype
                .id
                .starts_with(&format!("openEHR-EHR-{}.", archetype.class)),
            "{archetype:?}"
        );
    }
    Ok(())
}

#[test]
fn the_query_parses_back_to_the_tree_it_was_printed_from() -> TestResult {
    assert_eq!(laboratory::query(), parser::parse_str(&laboratory::aql())?);
    Ok(())
}

#[test]
fn the_query_names_its_patient_by_parameter_alone() {
    let aql = laboratory::aql();
    assert!(aql.contains(&format!("${PATIENT}")), "{aql}");
    assert!(aql.contains(&format!("${ISSUER}")), "{aql}");
    assert!(!aql.contains('\''), "no literal: {aql}");
    assert!(aql.starts_with("SELECT DISTINCT"), "{aql}");
    for archetype in ARCHETYPES {
        assert!(aql.contains(archetype.id), "{aql}");
    }
}

#[test]
fn the_query_sits_under_its_reserved_name_at_the_immutable_version() -> TestResult {
    let definition = laboratory::definition()?;
    assert_eq!(
        format!("{NAMESPACE}::{SLUG}"),
        definition.name().to_string()
    );
    assert!(reserved::reserves(definition.name()));
    assert_eq!(VERSION, definition.version());
    assert_eq!(SAVED, definition.saved());
    assert_eq!(laboratory::aql(), definition.aql());
    assert_eq!(laboratory::definition()?, definition, "the same every time");
    Ok(())
}

#[test]
fn the_query_feeds_a_row_of_the_laboratory_report_crosswalk() {
    assert!(LABORATORY.row(ELEMENT).is_some(), "{ELEMENT}");
}

#[tokio::test]
async fn the_gateway_and_the_testkit_name_one_result_context() {
    assert_eq!(
        laboratory::RESULT_CONTEXT,
        ferrofed_testkit::laboratory::RESULT_CONTEXT
    );
    assert!(
        eehrxf::mappings::LABORATORY
            .contexts()
            .contains(&laboratory::RESULT_CONTEXT),
        "the shipped project lists the result context"
    );
}

/// The laboratory report the gateway writes from the testkit's synthetic
/// composition, about the patient the identity binding describes with
/// `header`, as JSON text.
async fn written(header: &PatientHeader) -> Result<String, Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let composition = fixture::composition(
        dir.path(),
        &[("urn:oid:2.999.1", "synthetic-patient-0001")],
        (
            "7c4e1d20-0000-4000-8000-0000000008b1::cdr-a.example.org::1",
            &[],
        ),
    )?;
    let opt = std::fs::read_to_string(fixture::opt())?;
    let bundle = conforming::written(
        &Served::compile(Template::of(&opt, &[]), &[])?,
        (
            &composition,
            "urn:uuid:7c4e1d20-0000-4000-8000-0000000008b1",
        ),
        header,
        &Terminology::none(),
    )
    .await?;
    Ok(serde_json::to_string(&bundle)?)
}

#[tokio::test]
async fn transcoding_to_its_own_guide_leaves_a_loinc_coded_laboratory_report_as_recorded()
-> TestResult {
    let dir = tempfile::tempdir()?;
    let composition = fixture::composition(
        dir.path(),
        &[("urn:oid:2.999.1", "synthetic-patient-0001")],
        (
            "7c4e1d20-0000-4000-8000-0000000008b1::cdr-a.example.org::1",
            &[],
        ),
    )?;
    let opt = std::fs::read_to_string(fixture::opt())?;
    conforming::untouched(
        &Served::compile(Template::of(&opt, &[]), &[])?,
        (
            &composition,
            "urn:uuid:7c4e1d20-0000-4000-8000-0000000008b1",
        ),
        (&PatientHeader::default(), &[]),
        &MYHEALTH_EU_LABORATORY,
    )
    .await
}

/// A synthetic NPU code of the cholesterol result, which MyHealth@EU
/// Laboratory 9.2.0 `eHDSILabCodeWithExceptions` takes no system of.
const NPU: (&str, &str) = ("urn:oid:1.2.208.176.2.1", "NPU01566");

/// The testkit's composition with its analyte coded `NPU` in place of LOINC.
fn npu_composition(directory: &std::path::Path) -> Result<String, Box<dyn Error>> {
    let composition = fixture::composition(
        directory,
        &[("urn:oid:2.999.1", "synthetic-patient-0001")],
        (
            "7c4e1d20-0000-4000-8000-0000000008b1::cdr-a.example.org::1",
            &[],
        ),
    )?;
    let mut tree: serde_json::Value = serde_json::from_str(&composition)?;
    let mut recoded = 0;
    recode(&mut tree, &mut recoded);
    assert_eq!(1, recoded, "the analyte's one coding: {composition}");
    Ok(tree.to_string())
}

/// Recodes each `CODE_PHRASE` of `node` holding the LOINC analyte to `NPU`,
/// counting them in `recoded`.
fn recode(node: &mut serde_json::Value, recoded: &mut usize) {
    match node {
        serde_json::Value::Object(map) => {
            if map.get("code_string").and_then(serde_json::Value::as_str) == Some(fixture::ANALYTE)
            {
                map.insert(String::from("code_string"), serde_json::Value::from(NPU.1));
                if let Some(terminology) = map
                    .get_mut("terminology_id")
                    .and_then(serde_json::Value::as_object_mut)
                {
                    terminology.insert(String::from("value"), serde_json::Value::from(NPU.0));
                }
                *recoded += 1;
                return;
            }
            for value in map.values_mut() {
                recode(value, recoded);
            }
        }
        serde_json::Value::Array(items) => {
            for value in items.iter_mut() {
                recode(value, recoded);
            }
        }
        _ => {}
    }
}

// NOTE: MyHealth@EU Laboratory 9.2.0 Observation-resultslab-lab-myhealtheu binds Observation.code
// required to eHDSILabCodeWithExceptions; Implementing Regulation (EU) 2026/2083 Art 3(4).
#[tokio::test]
async fn under_its_own_guide_an_npu_coded_result_gains_its_loinc_code() -> TestResult {
    let (server, terminology) = conforming::transcoding_terminology().await?;
    wiremock::Mock::given(wiremock::matchers::method("POST"))
        .and(wiremock::matchers::path("/fhir/ConceptMap/$translate"))
        .and(wiremock::matchers::body_string_contains(NPU.1))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_raw(
            format!(
                r#"{{"resourceType":"Parameters","parameter":[{{"name":"result","valueBoolean":true}},{{"name":"match","part":[{{"name":"equivalence","valueCode":"equivalent"}},{{"name":"concept","valueCoding":{{"system":"http://loinc.org","code":"{}"}}}}]}}]}}"#,
                fixture::ANALYTE
            ),
            "application/fhir+json",
        ))
        .with_priority(1)
        .mount(&server)
        .await;
    let dir = tempfile::tempdir()?;
    let opt = std::fs::read_to_string(fixture::opt())?;
    let delivered = conforming::delivered(
        &Served::compile(Template::of(&opt, &[]), &[])?,
        (
            &npu_composition(dir.path())?,
            "urn:uuid:7c4e1d20-0000-4000-8000-0000000008b1",
        ),
        (&PatientHeader::default(), &[]),
        (&terminology, &MYHEALTH_EU_LABORATORY),
    )
    .await?;
    assert!(delivered.unbound.is_empty(), "{:?}", delivered.unbound);
    let bundle = serde_json::to_value(&delivered.bundle)?;
    let codings: Vec<(String, String)> = bundle["entry"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| &entry["resource"])
        .filter(|resource| resource["resourceType"] == "Observation")
        .flat_map(|observation| {
            observation["code"]["coding"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .filter_map(|coding| {
            Some((
                coding["system"].as_str()?.to_owned(),
                coding["code"].as_str()?.to_owned(),
            ))
        })
        .collect();
    assert!(
        codings.contains(&(NPU.0.to_owned(), NPU.1.to_owned())),
        "the recorded NPU coding stays: {codings:?}"
    );
    assert!(
        codings.contains(&(
            String::from("http://loinc.org"),
            fixture::ANALYTE.to_owned()
        )),
        "the LOINC code the binding takes is added: {codings:?}"
    );
    Ok(())
}

/// Every error FerroBRIDGE's validator finds in `document` against
/// `Bundle-eu-lab`, over the Laboratory Report package and its dependency
/// closure.
async fn breaks(document: &str) -> Result<Vec<String>, Box<dyn Error>> {
    conforming::breaks(
        document,
        LAB_BUNDLE,
        (fixture::package(), fhir_packages::dependencies()?),
    )
    .await
}

#[tokio::test]
async fn a_written_laboratory_report_conforms_to_bundle_eu_lab() -> TestResult {
    let header = PatientHeader {
        names: vec![PersonName {
            family: Some(String::from("SENTINEL-FAMILY-l4b2")),
            ..PersonName::default()
        }],
        birth_date: Some(String::from("1970-01-01")),
        ..PatientHeader::default()
    };
    let text = written(&header).await?;
    let breaks = breaks(&text).await?;
    assert!(breaks.is_empty(), "{breaks:#?}");
    ferrofed_testkit::emit::document(
        ferrofed_testkit::emit::Lane::Laboratory,
        "ferrofed-eehrxf-laboratory-report",
        &text,
    )?;
    Ok(())
}

#[tokio::test]
async fn a_laboratory_report_of_a_patient_the_binding_holds_nothing_of_conforms() -> TestResult {
    let breaks = breaks(&written(&PatientHeader::default()).await?).await?;
    assert!(breaks.is_empty(), "{breaks:#?}");
    Ok(())
}

#[tokio::test]
async fn the_composition_names_the_member_its_custodian() -> TestResult {
    let bundle: serde_json::Value =
        serde_json::from_str(&written(&PatientHeader::default()).await?)?;
    let custodian = conforming::custodian(&bundle)?;
    assert_eq!(custodian["resourceType"], "Organization", "{custodian}");
    assert_eq!(custodian["name"], conforming::MEMBER, "{custodian}");
    Ok(())
}

/// The version id the parent-template tests name their composition by.
const PARENT_VERSION: &str = "7c4e1d20-0000-4000-8000-0000000008b2::cdr-a.example.org::1";

/// The laboratory mapping compiled against the shipped template, reading the
/// compositions of its parent `KDS_Laborbericht` as well, when `parent`.
fn served(parent: bool) -> Result<Served, Box<dyn Error>> {
    let opt = std::fs::read_to_string(fixture::opt())?;
    let kds = std::fs::read_to_string(fixture::parent_opt())?;
    let parents = if parent {
        vec![Template::Opt14(&kds)]
    } else {
        Vec::new()
    };
    Ok(Served::compile(Template::of(&opt, &[]), &parents)?)
}

/// What `served` writes from `composition`, about a patient the binding
/// holds nothing of.
async fn from(served: &Served, composition: &str) -> Result<Bundle, ServedError> {
    conforming::attested(
        served,
        (composition, "urn:uuid:7c4e1d20-0000-4000-8000-0000000008b2"),
        (&PatientHeader::default(), &[]),
        &Terminology::none(),
    )
    .await
}

/// The code and the value of each `Observation` of `bundle`.
fn results(bundle: &Bundle) -> Result<Vec<serde_json::Value>, Box<dyn Error>> {
    let tree = serde_json::to_value(bundle)?;
    Ok(tree
        .get("entry")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.get("resource"))
        .filter(|resource| {
            resource
                .get("resourceType")
                .and_then(serde_json::Value::as_str)
                == Some("Observation")
        })
        .map(|observation| {
            serde_json::json!({
                "code": observation.get("code"),
                "value": observation.get("valueQuantity"),
                "range": observation.get("referenceRange"),
            })
        })
        .collect())
}

// NOTE: eehrxf 0.53 Project::parents and Mapping::reading; a member records laboratory reports
// under the published KDS_Laborbericht, which ferrobridge_laborbericht.v1.0.0 specialises.
#[tokio::test]
async fn a_composition_of_the_shipped_template_is_written_by_the_mapping_reading_its_parent()
-> TestResult {
    let dir = tempfile::tempdir()?;
    let composition = fixture::composition(
        dir.path(),
        &[("urn:oid:2.999.1", "synthetic-patient-0001")],
        (PARENT_VERSION, &[]),
    )?;
    let bundle = from(&served(true)?, &composition).await?;
    let breaks = breaks(&serde_json::to_string(&bundle)?).await?;
    assert!(breaks.is_empty(), "{breaks:#?}");
    assert_eq!(1, results(&bundle)?.len(), "the one result");
    Ok(())
}

#[tokio::test]
async fn a_composition_of_kds_laborbericht_is_written_as_the_same_conforming_report() -> TestResult
{
    let dir = tempfile::tempdir()?;
    let identifiers = [("urn:oid:2.999.1", "synthetic-patient-0001")];
    let shipped = fixture::composition(dir.path(), &identifiers, (PARENT_VERSION, &[]))?;
    let parent = fixture::parent_composition(dir.path(), &identifiers, (PARENT_VERSION, &[]))?;
    assert!(
        parent.contains(&format!(r#""value":"{}""#, fixture::PARENT)),
        "the composition is of the parent template"
    );
    let served = served(true)?;
    let bundle = from(&served, &parent).await?;
    let breaks = breaks(&serde_json::to_string(&bundle)?).await?;
    assert!(breaks.is_empty(), "{breaks:#?}");
    assert_eq!(
        results(&from(&served, &shipped).await?)?,
        results(&bundle)?,
        "a composition of either template maps to the same results"
    );
    Ok(())
}

#[tokio::test]
async fn without_its_parent_the_mapping_does_not_map_a_kds_laborbericht_composition() -> TestResult
{
    let dir = tempfile::tempdir()?;
    let parent = fixture::parent_composition(
        dir.path(),
        &[("urn:oid:2.999.1", "synthetic-patient-0001")],
        (PARENT_VERSION, &[]),
    )?;
    let refused = from(&served(false)?, &parent).await;
    assert!(
        matches!(refused, Err(ServedError::Run(_))),
        "a template the mapping was not compiled against: {refused:?}"
    );
    Ok(())
}

#[test]
fn a_parent_the_shipped_project_does_not_declare_is_refused() -> TestResult {
    let opt = std::fs::read_to_string(fixture::opt())?;
    let refused = Served::compile(Template::of(&opt, &[]), &[Template::Opt14(&opt)]);
    assert!(
        matches!(refused, Err(ServedError::Parent(_))),
        "the shipped template is no parent of itself: {refused:?}"
    );
    Ok(())
}
