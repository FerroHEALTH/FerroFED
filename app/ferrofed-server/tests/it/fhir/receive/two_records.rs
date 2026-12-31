// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! A report the gateway writes for a patient its member holds two records of
//! (#2602): the document list and the report itself say so. No specification
//! governs a member with two records: our own design.

use std::error::Error;

use ferrofed_testkit::{laboratory as report, pdqm_stub};
use http::StatusCode;
use serde_json::Value;

use super::super::supplier;
use super::laboratory::{LAB_VERSION, holding, lab_composition, receiving};
use super::{gateway_with, golden, rows};
use crate::facade::{EHR_A, EHR_B, NAMESPACE, PATIENT, settings_with_room};
use crate::fhir::TestResult;
use crate::fhir::list::{binary, entries, list};
use crate::support::call;

/// The patient's second record at node A.
const SECOND_A: &str = "3333cccc-3333-4333-8333-333333333333";

/// The text of the list of node A's one laboratory report and of the report
/// read through its attachment, the patient having `records` at node A.
async fn listed_and_read(records: &[&str]) -> Result<(String, String), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let composition = lab_composition(dir.path())?;
    let row = golden::report_row(&composition, LAB_VERSION, report::TEMPLATE, None)?;
    let a = holding(&row, Some(&composition)).await;
    let b = holding("", None).await;
    let pdq = supplier().await;
    let mut known: Vec<_> = records
        .iter()
        .map(|ehr_id| (NAMESPACE, PATIENT, "node-a", *ehr_id))
        .collect();
    known.push((NAMESPACE, PATIENT, "node-b", EHR_B));
    let app = gateway_with(
        dir.path(),
        (&a, &b),
        (
            &rows(&known),
            &receiving(dir.path(), &pdqm_stub::base_url(&pdq))?,
        ),
        &settings_with_room(),
    )?;
    let (status, listed) = call(app.clone(), list("&type=11502-2")?).await?;
    assert_eq!(StatusCode::OK, status, "{listed}");
    let bundle: Value = serde_json::from_str(&listed)?;
    let matches = entries(&bundle, "match");
    let [reference] = matches.as_slice() else {
        return Err(format!("the one report is listed once: {bundle}").into());
    };
    let url = reference
        .pointer("/content/0/attachment/url")
        .and_then(Value::as_str)
        .ok_or("an attachment url")?;
    let (status, read) = call(app, binary(url)?).await?;
    assert_eq!(StatusCode::OK, status, "{read}");
    Ok((listed, read))
}

#[tokio::test]
async fn the_list_and_the_report_say_that_the_member_holds_two_records() -> TestResult {
    let (listed, read) = listed_and_read(&[EHR_A, SECOND_A]).await?;
    assert_eq!(
        1,
        listed
            .matches("node-a-pub was asked for 2 records of this patient")
            .count(),
        "{listed}"
    );
    assert!(!listed.contains("node-b-pub was asked"), "{listed}");
    assert!(
        read.contains("This document is written from one of 2 records"),
        "{read}"
    );
    Ok(())
}

#[tokio::test]
async fn one_record_is_not_remarked_on() -> TestResult {
    let (listed, read) = listed_and_read(&[EHR_A]).await?;
    assert!(!listed.contains("records of this patient"), "{listed}");
    assert!(!read.contains("written from one of"), "{read}");
    Ok(())
}
