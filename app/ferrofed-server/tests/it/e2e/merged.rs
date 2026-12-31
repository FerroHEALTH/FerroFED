// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! What FerroPIX answers after a merge, after its undo and after a record is
//! taken out of a person, and which records the gateway then asks (#2602).
//!
//! Node A keeps its EHRs under the pseudonyms FerroPIX makes, the one kind of
//! identifier it answers as `old`; node B feeds its own `ehr_id`s. PIXm 3.1.0
//! §2:3.83.4.2.2.1 answers "each business identifier for the patient" and
//! says nothing of `Identifier.use`; FHIR R4 names account merges as a ground
//! for `old`. No specification governs what a gateway does with it: our own
//! design.
#![expect(
    clippy::disallowed_types,
    reason = "the test's fixtures and wire assertions are JSON"
)]

use std::error::Error;

use axum::Router;
use ferrofed_testkit::containers;
use ferrofed_testkit::containers::ferropix::{self, Client, FerroPix, SOURCE, STEWARD};
use ferrofed_testkit::mock::Server;
use http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::e2e::TestResult;
use crate::e2e::pixm::{DOMAIN_A, DOMAIN_B, pixm_resolver_at};
use crate::facade::{body, gateway_within, node_answering, post, received, registry, schema};
use crate::support::call;

/// The local numbers of a registration office, which the queries name.
const OFFICE: &str = "urn:oid:2.999.7.1";

/// The number both records of one patient carry.
const NATIONAL: &str = "urn:oid:2.999.7.2";

/// The `ehr_id` node B feeds.
const EHR_B: &str = "4444dddd-4444-4444-8444-444444444444";

/// FerroPIX with node A's `ehr_id` domain as a pseudonym domain, and the
/// gateway over two mock members that resolves through it.
struct Fixture {
    pix: FerroPix,
    http: reqwest::Client,
    a: Server,
    b: Server,
    app: Router,
    _dir: tempfile::TempDir,
}

/// What one query asked and answered.
struct Asked {
    /// The AQL each member received.
    a: Vec<String>,
    b: Vec<String>,
    /// Node A's entry in `meta.federation.endpoints[]`.
    endpoint_a: Value,
}

impl Fixture {
    async fn start() -> Result<Self, Box<dyn Error>> {
        let pix = ferropix::start(
            &[NATIONAL.to_owned()],
            &[OFFICE.to_owned(), DOMAIN_B.system()],
            (None, &[DOMAIN_A.system()]),
        )
        .await?;
        let a = node_answering("8849182a-1d4b-4e3d-a3f3-f303d2f4f34b::cdr-a.example.org::1").await;
        let b = node_answering("6ba7b810-9dad-41d1-80b4-00c04fd430c8::cdr-b.example.org::1").await;
        let dir = tempfile::tempdir()?;
        let resolver = pixm_resolver_at(
            &pix.fhir_base(),
            &pix.token_endpoint(),
            &pix.trust_roots_file(),
        );
        let (profile, tables) = resolver
            .split_once("\n\n")
            .ok_or("a profile, then tables")?;
        let app = gateway_within(
            dir.path(),
            &registry(&a.uri(), &b.uri(), ""),
            profile,
            tables,
            (8_000, 9_000),
        )?;
        Ok(Self {
            pix,
            http: reqwest::Client::builder().build()?,
            a,
            b,
            app,
            _dir: dir,
        })
    }

    /// Sends `sent` to FerroPIX at `path` as `client` and returns its answer.
    async fn pix(
        &self,
        (client, method, path): (Client, Method, &str),
        sent: Option<&Value>,
    ) -> Result<Value, Box<dyn Error>> {
        let mut request = self
            .http
            .request(method, format!("{}{path}", self.pix.origin()))
            .bearer_auth(self.pix.token(client)?);
        if let Some(sent) = sent {
            let media = if client == SOURCE {
                "application/fhir+json"
            } else {
                "application/json"
            };
            request = request.header("content-type", media).body(sent.to_string());
        }
        let answer = request.send().await?;
        let status = answer.status();
        let text = answer.text().await?;
        if !status.is_success() {
            return Err(format!("FerroPIX answered {path} with {status}: {text}").into());
        }
        Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    /// Feeds `patient` as the record `value` of `system` (ITI-104).
    async fn feed(&self, (system, value): (&str, &str), patient: &Value) -> TestResult {
        let path = format!("/fhir/Patient?identifier={system}%7C{value}");
        self.pix((SOURCE, Method::PUT, &path), Some(patient))
            .await?;
        Ok(())
    }

    /// Queries the patient the office knows under `number`.
    async fn query(&self, number: &str) -> Result<Asked, Box<dyn Error>> {
        let (seen_a, seen_b) = (
            received(&self.a).await?.len(),
            received(&self.b).await?.len(),
        );
        let aql = format!(
            "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c \
             WHERE e/ehr_status/subject/external_ref/id/value = '{number}' \
             AND e/ehr_status/subject/external_ref/namespace = '{OFFICE}'"
        );
        let (status, text) = call(self.app.clone(), post(body(&aql)?)?).await?;
        assert_eq!(StatusCode::OK, status, "{text}");
        schema::validate(&text)?;
        let answer: Value = serde_json::from_str(&text)?;
        let endpoint_a = answer
            .pointer("/meta/federation/endpoints")
            .and_then(Value::as_array)
            .and_then(|all| {
                all.iter()
                    .find(|one| one.get("id").and_then(Value::as_str) == Some("node-a-pub"))
            })
            .cloned()
            .ok_or("node A is reported")?;
        Ok(Asked {
            a: received(&self.a).await?.split_off(seen_a),
            b: received(&self.b).await?.split_off(seen_b),
            endpoint_a,
        })
    }

    /// Takes the record `value` of `system` out of the person the office knows
    /// under `number`, as a steward does.
    async fn take_out(&self, number: &str, (system, value): (&str, &str)) -> TestResult {
        let query = format!("/fhir/Patient/$ihe-pix?sourceIdentifier={OFFICE}%7C{number}");
        let answer = self
            .pix((ferropix::CONSUMER, Method::GET, &query), None)
            .await?;
        let person = answer["parameter"]
            .as_array()
            .and_then(|all| all.iter().find(|one| one["name"] == "targetId"))
            .and_then(|one| one["valueReference"]["reference"].as_str())
            .and_then(|reference| reference.strip_prefix("Patient/"))
            .ok_or("the person")?;
        let at = format!("/operator/persons/{person}");
        let page = self.pix((STEWARD, Method::GET, &at), None).await?;
        let record = page["records"]
            .as_array()
            .and_then(|all| {
                all.iter().find(|one| {
                    one["domain"]["system"] == system && one.to_string().contains(value)
                })
            })
            .ok_or("the record")?;
        let out = json!({
            "record": record["id"],
            "version": record["version"],
            "reason": "synthetic: two patients",
        });
        self.pix(
            (STEWARD, Method::POST, &format!("{at}/separate")),
            Some(&out),
        )
        .await?;
        Ok(())
    }

    /// The one `ehr_id` node A is asked for when the patient is `number`.
    async fn only_record(&self, number: &str) -> Result<String, Box<dyn Error>> {
        let asked = self.query(number).await?;
        for remark in ["ehr_count", "former_ehr_ids"] {
            assert_eq!(
                None,
                asked.endpoint_a.get(remark),
                "one record in use is not remarked on"
            );
        }
        let [sent] = asked.a.as_slice() else {
            return Err(format!("one request: {:?}", asked.a).into());
        };
        let (_, scoped) = sent
            .split_once("e/ehr_id/value = '")
            .ok_or("one ehr_id scopes the query")?;
        let (ehr_id, _) = scoped.split_once('\'').ok_or("a literal")?;
        Ok(ehr_id.to_owned())
    }
}

/// The `Patient` of the record `identifiers` names first, of the given name
/// `given` born on `born`.
fn patient(identifiers: &[(&str, &str)], (given, born): (&str, &str)) -> Value {
    let identifiers: Vec<Value> = identifiers
        .iter()
        .map(|(system, value)| json!({"system": system, "value": value}))
        .collect();
    json!({
        "resourceType": "Patient",
        "identifier": identifiers,
        "name": [{"family": "Synthetic", "given": [given]}],
        "birthDate": born,
    })
}

#[tokio::test]
async fn a_merged_patients_other_record_is_read_as_a_former_one_until_the_merge_is_undone()
-> TestResult {
    if !containers::e2e_enabled() {
        return Ok(());
    }
    let fixture = Box::pin(Fixture::start()).await?;
    let (one, other) = (("Ada", "1966-08-17"), ("Bea", "1971-03-05"));
    fixture
        .feed((OFFICE, "H-1"), &patient(&[(OFFICE, "H-1")], one))
        .await?;
    fixture
        .feed((OFFICE, "H-2"), &patient(&[(OFFICE, "H-2")], other))
        .await?;
    let first = fixture.only_record("H-1").await?;
    let second = fixture.only_record("H-2").await?;
    assert_ne!(first, second, "two persons, two records");

    // NOTE: PIXm 3.1.0 §2:3.104.4.2, Resolve Duplicate Patient.
    let mut subsumed = patient(&[(OFFICE, "H-2")], other);
    subsumed["active"] = json!(false);
    subsumed["link"] = json!([{
        "type": "replaced-by",
        "other": {"identifier": {"system": OFFICE, "value": "H-1"}},
    }]);
    fixture.feed((OFFICE, "H-2"), &subsumed).await?;
    let asked = fixture.query("H-1").await?;
    assert_eq!(1, asked.a.len(), "one request asks for both: {:?}", asked.a);
    assert!(
        asked.a[0].contains(&format!("MATCHES {{'{first}', '{second}'}}")),
        "{:?}",
        asked.a
    );
    assert_eq!(json!(2), asked.endpoint_a["ehr_count"]);
    assert_eq!(json!([second]), asked.endpoint_a["former_ehr_ids"]);

    let steward = |method, path| (STEWARD, method, path);
    let merges = fixture
        .pix(steward(Method::GET, "/operator/merges"), None)
        .await?;
    let merge = merges["rows"][0]["id"].as_str().ok_or("the merge")?;
    let preview = format!("/operator/merges/preview?revert={merge}");
    let seen = fixture.pix(steward(Method::GET, &preview), None).await?;
    let undo = json!({
        "survivor_version": seen["survivor"]["version"],
        "reason": "synthetic revert",
    });
    let revert = format!("/operator/merges/{merge}/revert");
    fixture
        .pix(steward(Method::POST, &revert), Some(&undo))
        .await?;
    assert_eq!(first, fixture.only_record("H-1").await?, "its own alone");
    assert_eq!(second, fixture.only_record("H-2").await?, "its own alone");
    Ok(())
}

#[tokio::test]
async fn a_record_taken_out_of_the_patient_is_not_asked_for_again() -> TestResult {
    if !containers::e2e_enabled() {
        return Ok(());
    }
    let fixture = Box::pin(Fixture::start()).await?;
    let who = ("Ada", "1966-08-17");
    let number = (NATIONAL, "synthetic-0001");
    fixture
        .feed((OFFICE, "H-1"), &patient(&[(OFFICE, "H-1"), number], who))
        .await?;
    let system = DOMAIN_B.system();
    fixture
        .feed((&system, EHR_B), &patient(&[(&system, EHR_B), number], who))
        .await?;
    let asked = fixture.query("H-1").await?;
    let [sent] = asked.b.as_slice() else {
        return Err(format!("node B is asked while linked: {:?}", asked.b).into());
    };
    assert!(sent.contains(EHR_B), "{sent}");

    fixture.take_out("H-1", (&system, EHR_B)).await?;
    let asked = fixture.query("H-1").await?;
    assert!(asked.b.is_empty(), "taken out, never `old`: {:?}", asked.b);
    Ok(())
}

// NOTE: FerroHEALTH/FerroPIX#1466: a FerroPIX without that repair still answers the pseudonym of
// the person taken out at the first one, and this case is red against it.
#[tokio::test]
async fn a_merged_record_taken_out_leaves_no_pseudonym_with_the_other_person() -> TestResult {
    if !containers::e2e_enabled() {
        return Ok(());
    }
    let fixture = Box::pin(Fixture::start()).await?;
    let (one, other) = (("Ada", "1966-08-17"), ("Bea", "1971-03-05"));
    fixture
        .feed((OFFICE, "H-1"), &patient(&[(OFFICE, "H-1")], one))
        .await?;
    fixture
        .feed((OFFICE, "H-2"), &patient(&[(OFFICE, "H-2")], other))
        .await?;
    let first = fixture.only_record("H-1").await?;
    let second = fixture.only_record("H-2").await?;
    let mut subsumed = patient(&[(OFFICE, "H-2")], other);
    subsumed["active"] = json!(false);
    subsumed["link"] = json!([{
        "type": "replaced-by",
        "other": {"identifier": {"system": OFFICE, "value": "H-1"}},
    }]);
    fixture.feed((OFFICE, "H-2"), &subsumed).await?;
    fixture.take_out("H-1", (OFFICE, "H-2")).await?;
    assert_eq!(first, fixture.only_record("H-1").await?, "its own alone");
    assert_eq!(second, fixture.only_record("H-2").await?, "its own again");
    Ok(())
}
