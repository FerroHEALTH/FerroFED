// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The list entry of a report the gateway writes on read: the description
//! the European interoperability component writes from the member's
//! composition, held to HL7 Europe EU Health Data API
//! `EehrxfMhdDocumentReference` and MyHealth@EU `DocumentReference-minimal`
//! (`myhealth.eu.fhir.ncp-api` 10.0.0-ci) by FerroBRIDGE's validator, and
//! the entries of a patient summary the gateway lists, held to the latter.
//! Every entry populates each element the latter obliges the Responding
//! NCP to populate (#2427).

use std::error::Error;
use std::path::PathBuf;

use eehrxf::document::metadata::DOCUMENT_REFERENCE_VERSION;
use ferrobridge_validator::issue::Severity;
use ferrobridge_validator::set::PackageSet;
use ferrobridge_validator::validate::Validator;
use ferrofed_eehrxf::list::written::{self, Undescribed, Writing};
use ferrofed_eehrxf::list::{self, Fetched, Listing};
use ferrofed_eehrxf::report::Written;
use ferrofed_eehrxf::summary::Organisation;
use ferrofed_testkit::fhir_packages;
use fhir_types::codec::{Json as _, Value};
use fhir_types::r4::document_reference::DocumentReference;
use serde_json::json;

/// The canonical URL of MyHealth@EU `DocumentReference-minimal`.
const MINIMAL: &str =
    "http://fhir.ehdsi.eu/ncp-api/StructureDefinition/DocumentReference-minimal-myhealtheu";

/// The canonical URL of the HL7 Europe Patient Summary document `Bundle`,
/// the profile a member's own summary claims.
const EPS_BUNDLE: &str = "http://hl7.eu/fhir/eps/StructureDefinition/bundle-eu-eps";

/// The canonical URL of the `NCPeH` API's Responding NCP actor.
const RESPONDING_NCP: &str = "http://fhir.ehdsi.eu/ncp-api/ActorDefinition/RespondingNCP";

/// The canonical URL of the FHIR obligation extension.
const OBLIGATION: &str = "http://hl7.org/fhir/StructureDefinition/obligation";

/// The canonical URL of HL7 Europe `EehrxfMhdDocumentReference`.
const EEHRXF_MHD: &str =
    "http://hl7.eu/fhir/health-data-api/StructureDefinition/EehrxfMhdDocumentReference";

/// A synthetic organisation named `name`.
fn organisation(name: &str) -> Organisation {
    Organisation {
        id: name.to_lowercase().replace(' ', "-"),
        name: Some(name.to_owned()),
        identifiers: vec![("urn:oid:2.999.7".to_owned(), name.to_lowercase())],
    }
}

/// The entry of a synthetic composition of the category `written`.
fn entry(written: Written, composition: &str) -> Result<DocumentReference, Undescribed> {
    let (operator, custodian) = (
        organisation("Synthetic operator"),
        organisation("Synthetic member"),
    );
    written::entry(
        Writing {
            written,
            composition,
            operator: &operator,
            custodian: &custodian,
        },
        (
            "synthetic-entry",
            "urn:uuid:7c4e1d20-0000-4000-8000-0000000008b1",
        ),
        LISTING,
        "Binary/synthetic-token",
    )
}

/// The one finding a patient summary entry gives against
/// `DocumentReference-minimal-myhealtheu`, whose `type` value set names no
/// patient summary code.
const UNBOUND_SUMMARY_TYPE: &str = "DocumentReference.type: DocumentReference.type is bound (required) to http://fhir.ehdsi.eu/ncp-api/ValueSet/eHDSIDocumentTypes, and the value holds no code of it";

/// What every synthetic entry names of its list.
const LISTING: Listing<'static> = Listing {
    system: "urn:oid:2.999.1",
    value: "synthetic-patient-0001",
    patient: "synthetic-patient",
    date: "2026-11-25T08:00:00Z",
};

/// A synthetic composition at version 2, in Dutch of the Netherlands, of
/// one service period.
fn composition() -> String {
    json!({
        "_type": "COMPOSITION",
        "uid": {"value": "7c4e1d20-0000-4000-8000-0000000008b1::cdr-a.example.org::2"},
        "language": {"code_string": "nl"},
        "territory": {"code_string": "NL"},
        "context": {
            "start_time": {"value": "2026-11-20T09:00:00Z"},
            "end_time": {"value": "2026-11-20T11:00:00Z"}
        }
    })
    .to_string()
}

/// Every error or fatal issue FerroBRIDGE's validator finds in `reference`
/// against `profile`, over `packages`.
fn breaks(
    reference: &DocumentReference,
    profile: &str,
    set: &PackageSet,
) -> Result<Vec<String>, Box<dyn Error>> {
    let report =
        Validator::new(set).validate_against(&Value::Object(reference.to_json()?), profile)?;
    Ok(report
        .issues()
        .iter()
        .filter(|issue| matches!(issue.severity, Severity::Error | Severity::Fatal))
        .map(|issue| format!("{}: {}", issue.expression, issue.message))
        .collect())
}

/// The MyHealth@EU `NCPeH` API package and its dependency closure.
fn ncp_api() -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut packages = vec![fhir_packages::ncp_api()];
    packages.extend(fhir_packages::ncp_api_dependencies()?);
    Ok(packages)
}

/// The EU Health Data API package and its dependency closure.
fn health_data_api() -> Result<Vec<PathBuf>, Box<dyn Error>> {
    Ok(fhir_packages::imaging_dependencies()?)
}

#[test]
fn each_written_entry_is_the_components_description_of_its_composition()
-> Result<(), Box<dyn Error>> {
    for (written, code) in [
        (Written::Laboratory, "11502-2"),
        (Written::Discharge, "34105-7"),
        (Written::Imaging, "18748-4"),
    ] {
        let reference = serde_json::to_value(entry(written, &composition())?.to_json()?)?;
        assert_eq!(reference["meta"]["profile"][0], EEHRXF_MHD);
        assert_eq!(
            reference["masterIdentifier"],
            json!({
                "system": "urn:ietf:rfc:3986",
                "type": {"coding": [{
                    "system": "https://profiles.ihe.net/ITI/MHD/CodeSystem/IHE.MHD.MHDIdentifierType",
                    "code": "uniqueId"
                }]},
                "use": "usual",
                "value": "urn:uuid:7c4e1d20-0000-4000-8000-0000000008b1"
            })
        );
        assert_eq!(reference["type"]["coding"][0]["code"], code);
        assert_eq!(
            reference["subject"]["reference"],
            "Patient/synthetic-patient"
        );
        assert_eq!(reference["date"], "2026-11-25T08:00:00Z");
        assert!(reference["description"].is_string());
        // Annex III Table 1: version, language and period come from the composition.
        assert_eq!(
            reference["extension"][0],
            json!({"url": DOCUMENT_REFERENCE_VERSION, "valueString": "2"})
        );
        assert_eq!(reference["content"][0]["attachment"]["language"], "nl-NL");
        assert_eq!(
            reference["content"][0]["attachment"]["url"],
            "Binary/synthetic-token"
        );
        assert_eq!(
            reference["content"][0]["attachment"]["creation"],
            "2026-11-25T08:00:00Z"
        );
        assert_eq!(
            reference["context"]["period"],
            json!({"start": "2026-11-20T09:00:00Z", "end": "2026-11-20T11:00:00Z"})
        );
        // One category: the document category and the priority category beside it.
        let codings = reference["category"][0]["coding"]
            .as_array()
            .ok_or("one category with codings")?;
        assert_eq!(reference["category"].as_array().map(Vec::len), Some(1));
        assert_eq!(codings.len(), 2, "{codings:?}");
        assert_eq!(codings[1]["code"], written.code());
        assert_eq!(reference["content"][0]["format"]["code"], written.bundle());
        assert_eq!(reference["custodian"]["display"], "Synthetic member");
    }
    Ok(())
}

#[test]
fn a_written_entry_validates_against_both_guides() -> Result<(), Box<dyn Error>> {
    // Each guide's package set is read once for the three entries: reading one
    // inflates and parses about thirty packages and three reads per guide outran the test timeout.
    let health_data: PackageSet = PackageSet::load(health_data_api()?)?;
    let ncp: PackageSet = PackageSet::load(ncp_api()?)?;
    for written in [Written::Laboratory, Written::Discharge, Written::Imaging] {
        let reference = entry(written, &composition())?;
        let mhd = breaks(&reference, EEHRXF_MHD, &health_data)?;
        assert!(mhd.is_empty(), "{written:?}: {mhd:#?}");
        let minimal = breaks(&reference, MINIMAL, &ncp)?;
        assert!(minimal.is_empty(), "{written:?}: {minimal:#?}");
    }
    Ok(())
}

#[test]
fn a_summary_entry_validates_against_both_guides_but_for_its_type() -> Result<(), Box<dyn Error>> {
    let ncp: PackageSet = PackageSet::load(ncp_api()?)?;
    let health_data: PackageSet = PackageSet::load(health_data_api()?)?;
    let custodian = organisation("Synthetic member");
    let on_demand = list::on_demand(
        (
            "synthetic-summary",
            "urn:uuid:7c4e1d20-0000-4000-8000-0000000008b2",
        ),
        LISTING,
        &custodian,
    );
    let native = list::native(
        ("synthetic-native", ("urn:oid:2.999.4.2", "synthetic-doc-a")),
        LISTING,
        &custodian,
        Fetched {
            content_type: "application/fhir+json".to_owned(),
            url: "Binary/synthetic-token".to_owned(),
            hash: "2jmj7l5rSw0yVb/vlWAYkK/YBwk=".to_owned(),
            size: 0,
            creation: "2026-11-20T09:30:00+01:00".to_owned(),
            profile: Some(EPS_BUNDLE.to_owned()),
        },
    );
    for (entry, creation) in [
        (on_demand, "2026-11-25T08:00:00Z"),
        (native, "2026-11-20T09:30:00+01:00"),
    ] {
        let json = serde_json::to_value(entry.to_json()?)?;
        assert_eq!(json["content"][0]["attachment"]["creation"], creation);
        let mhd = breaks(&entry, EEHRXF_MHD, &health_data)?;
        assert!(mhd.is_empty(), "{json}: {mhd:#?}");
        // NOTE: NCPeH API 10.0.0-ci eHDSIDocumentTypes holds the laboratory, discharge and imaging
        // report types alone, so no patient summary code meets its required binding (A124).
        let minimal = breaks(&entry, MINIMAL, &ncp)?;
        assert_eq!(minimal, [UNBOUND_SUMMARY_TYPE], "{json}");
    }
    Ok(())
}

#[test]
fn a_composition_with_no_version_gives_no_entry() {
    let unversioned =
        json!({"_type": "COMPOSITION", "language": {"code_string": "en"}}).to_string();
    assert!(matches!(
        entry(Written::Laboratory, &unversioned),
        Err(Undescribed::Document(_))
    ));
    assert!(matches!(
        entry(Written::Laboratory, "not json"),
        Err(Undescribed::Json(_))
    ));
}

/// Every obligation `profile` in `set` places on the Responding NCP, as
/// `(element path, code)`.
fn obligations(set: &PackageSet, profile: &str) -> Result<Vec<(String, String)>, Box<dyn Error>> {
    let definition = serde_json::to_value(set.structure_definition(profile)?.to_json()?)?;
    let elements = definition
        .pointer("/differential/element")
        .and_then(serde_json::Value::as_array)
        .ok_or("a differential")?;
    let members = |value: &serde_json::Value, name: &str| {
        value
            .get(name)
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let text = |value: &serde_json::Value, name: &str| {
        value
            .get(name)
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
    };
    let mut found = Vec::new();
    for element in elements {
        for obligation in members(element, "extension")
            .iter()
            .filter(|extension| text(extension, "url").as_deref() == Some(OBLIGATION))
        {
            let parts = members(obligation, "extension");
            let part = |name: &str, kind: &str| {
                parts
                    .iter()
                    .find(|part| text(part, "url").as_deref() == Some(name))
                    .and_then(|part| text(part, kind))
            };
            if part("actor", "valueCanonical").as_deref() == Some(RESPONDING_NCP)
                && let Some(code) = part("code", "valueCode")
            {
                let path = text(element, "path").ok_or("an element path")?;
                found.push((path, code));
            }
        }
    }
    Ok(found)
}

/// Whether `value` holds the element at `path`, every member of an array on
/// the way holding it, and an array at its end holding one member at least.
fn holds(value: &serde_json::Value, path: &[&str]) -> bool {
    match (value, path.split_first()) {
        (serde_json::Value::Array(members), _) => {
            !members.is_empty() && members.iter().all(|member| holds(member, path))
        }
        (serde_json::Value::Null, _) => false,
        (_, None) => true,
        (serde_json::Value::Object(object), Some((head, rest))) => {
            object.get(*head).is_some_and(|child| holds(child, rest))
        }
        _ => false,
    }
}

#[test]
fn every_entry_populates_what_the_ncp_api_obliges_the_responding_ncp_to_populate()
-> Result<(), Box<dyn Error>> {
    let ncp: PackageSet = PackageSet::load(ncp_api()?)?;
    let obligations = obligations(&ncp, MINIMAL)?;
    let populated: Vec<&str> = obligations
        .iter()
        .filter(|(_, code)| code.ends_with(":populate"))
        .map(|(path, _)| path.as_str())
        .collect();
    // NCPeH API 10.0.0-ci of 2026-12-17: category SHALL:populate, content.format SHOULD:populate.
    for path in [
        "DocumentReference.category",
        "DocumentReference.content.format",
    ] {
        assert!(populated.contains(&path), "{path}: {obligations:?}");
    }
    let custodian = organisation("Synthetic member");
    let mut entries = vec![
        list::on_demand(
            (
                "synthetic-summary",
                "urn:uuid:7c4e1d20-0000-4000-8000-0000000008b2",
            ),
            LISTING,
            &custodian,
        ),
        list::native(
            ("synthetic-native", ("urn:oid:2.999.4.2", "synthetic-doc-a")),
            LISTING,
            &custodian,
            Fetched {
                content_type: "application/fhir+json".to_owned(),
                url: "Binary/synthetic-token".to_owned(),
                hash: "2jmj7l5rSw0yVb/vlWAYkK/YBwk=".to_owned(),
                size: 0,
                creation: "2026-11-20T09:30:00+01:00".to_owned(),
                profile: Some(EPS_BUNDLE.to_owned()),
            },
        ),
    ];
    for written in [
        Written::Laboratory,
        Written::Discharge,
        Written::Imaging,
        Written::Vaccination,
    ] {
        entries.push(entry(written, &composition())?);
    }
    for reference in entries {
        let json = serde_json::to_value(reference.to_json()?)?;
        for path in &populated {
            let steps: Vec<&str> = path.split('.').skip(1).collect();
            assert!(holds(&json, &steps), "{path} is not populated: {json}");
        }
        // NOTE: IHE MHD 4.2.5 Minimal holds docStatus to 0..0, which the NCPeH API's
        // SHALL:able-to-populate cannot lift on an entry held to EehrxfMhdDocumentReference (A124).
        assert!(json.get("docStatus").is_none(), "{json}");
    }
    assert!(
        obligations.contains(&(
            "DocumentReference.docStatus".to_owned(),
            "SHALL:able-to-populate".to_owned()
        )),
        "{obligations:?}"
    );
    Ok(())
}

#[test]
fn a_native_entry_names_no_format_when_its_document_claims_no_profile() -> Result<(), Box<dyn Error>>
{
    let custodian = organisation("Synthetic member");
    let native = list::native(
        ("synthetic-native", ("urn:oid:2.999.4.2", "synthetic-doc-a")),
        LISTING,
        &custodian,
        Fetched {
            content_type: "application/fhir+json".to_owned(),
            url: "Binary/synthetic-token".to_owned(),
            hash: "2jmj7l5rSw0yVb/vlWAYkK/YBwk=".to_owned(),
            size: 0,
            creation: "2026-11-20T09:30:00+01:00".to_owned(),
            profile: None,
        },
    );
    let json = serde_json::to_value(native.to_json()?)?;
    assert!(json["content"][0].get("format").is_none(), "{json}");
    Ok(())
}
