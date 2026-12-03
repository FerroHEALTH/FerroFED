// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The read-back of the access records from the Audit Record Repository
//! (Regulation (EU) 2025/327 Art 9(2), Annex II 3.3 and 3.4): the gateway
//! searches the harness repository with ITI-81 (IHE `RESTful` ATNA §3.81)
//! for the records it delivered, and the health report and the metrics show
//! a record the repository lost, relabelled or keeps for another period,
//! until a read-back finds it whole again. A healthy repository reads back
//! `up`. No specification governs the read-back: our own design.
#![allow(
    clippy::panic_in_result_fn,
    reason = "test assertions in tests that return their setup errors"
)]

use std::error::Error;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use ferrofed_server::state::AppState;
use ferrofed_testkit::atna_feed::FeedRepository;
use ferrofed_testkit::mock::Server;
use http::StatusCode;
use serde::Deserialize;
use tokio::time::Instant;

use super::{LAB_REPORT, TestResult, accesses, composition, details, node_with_rows, settings};
use crate::facade::{NAMESPACE, PATIENT, body, post, settings_with_room};
use crate::feed_audit::SETTLE;
use crate::metrics::{count, parse};
use crate::support::call;

const UID: &str = "5d1e7c6e-2f43-4a51-9c3e-7a8b9c0d1e2f::cdr-a.example.org::1";

/// The `[audit.repository]` keys of a read-back every 200 ms, of a record
/// the moment it is written.
const READ_BACK: &str = "read_back_every = '200ms'\nread_back_settle = '1ms'\n";

/// The code system each origin is labelled in by default.
const ORIGIN_SYSTEM: &str = "https://ferrofed.eu/fhir/CodeSystem/access-log-origin";

/// The patient query selecting whole compositions.
fn compositions() -> String {
    format!(
        "SELECT c FROM EHR e CONTAINS COMPOSITION c \
         WHERE e/ehr_status/subject/external_ref/id/value = '{PATIENT}' \
         AND e/ehr_status/subject/external_ref/namespace = '{NAMESPACE}'"
    )
}

/// A gateway reading back from its own harness repository, with the nodes
/// it asks kept alive beside it.
struct ReadingBack {
    repository: FeedRepository,
    app: Router,
    state: Arc<AppState>,
    _nodes: (Server, Server),
    _dir: tempfile::TempDir,
}

impl ReadingBack {
    /// A gateway that has answered one patient query, its one access record
    /// delivered to the repository; returns it with that record as JSON.
    async fn after_one_access() -> Result<(Self, serde_json::Value), Box<dyn Error>> {
        let nodes = (
            node_with_rows(&[composition(LAB_REPORT, UID)]).await,
            node_with_rows(&[]).await,
        );
        let repository = FeedRepository::start().await;
        let dir = tempfile::tempdir()?;
        let uris = (nodes.0.uri(), nodes.1.uri());
        let settings = settings(
            dir.path(),
            (&uris.0, &uris.1),
            &repository,
            (READ_BACK, ""),
            "",
        )?;
        let state = Arc::new(AppState::build(&settings)?);
        let app = ferrofed_server::router(Arc::clone(&state), &settings_with_room());
        let (status, text) = call(app.clone(), post(body(&compositions())?)?).await?;
        assert_eq!(StatusCode::OK, status, "{text}");
        let records = accesses(&repository.wait_for(1, SETTLE).await)?;
        let [record] = records.as_slice() else {
            return Err(format!("one access record, got {}", records.len()).into());
        };
        let record = record.clone();
        Ok((
            Self {
                repository,
                app,
                state,
                _nodes: nodes,
                _dir: dir,
            },
            record,
        ))
    }

    /// The read-back's state and fault as `GET /operator/dependencies`
    /// reports them.
    async fn report(&self) -> Result<(Option<String>, Option<String>), Box<dyn Error>> {
        #[derive(Deserialize)]
        struct Report {
            audit_read_back: Option<String>,
            audit_read_back_fault: Option<String>,
        }
        let request = crate::support::dependencies_request()?;
        let (status, text) = call(self.app.clone(), request).await?;
        if status != StatusCode::OK {
            return Err(format!("/operator/dependencies answered {status}: {text}").into());
        }
        let report: Report = serde_json::from_str(&text)?;
        Ok((report.audit_read_back, report.audit_read_back_fault))
    }

    /// Waits up to [`SETTLE`] until the report shows `state` with `fault`,
    /// and returns what it showed last.
    async fn awaits(
        &self,
        state: &str,
        fault: Option<&str>,
    ) -> Result<(Option<String>, Option<String>), Box<dyn Error>> {
        let until = Instant::now() + SETTLE;
        loop {
            let report = self.report().await?;
            if (report.0.as_deref() == Some(state) && report.1.as_deref() == fault)
                || Instant::now() >= until
            {
                return Ok(report);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// The value of the metric `name`, with no label.
    fn metric(&self, name: &str) -> Result<Option<String>, Box<dyn Error>> {
        let samples = parse(&self.state.metrics().render()?)?;
        Ok(count(&samples, name, &[]))
    }
}

#[tokio::test]
async fn a_repository_that_keeps_every_record_whole_reads_back_up() -> TestResult {
    let (gateway, _) = ReadingBack::after_one_access().await?;
    assert_eq!(
        (Some("up".to_owned()), None),
        gateway.awaits("up", None).await?
    );
    assert!(
        !gateway.repository.log_used().is_empty(),
        "the read-back is an ITI-81 search the repository records (§3.81.5.1)"
    );
    assert_eq!(
        Some("0".to_owned()),
        gateway.metric("ferrofed_audit_read_back_faulted")?
    );
    Ok(())
}

#[tokio::test]
async fn a_record_the_repository_lost_is_reported_missing() -> TestResult {
    let (gateway, _) = ReadingBack::after_one_access().await?;
    let lost = gateway
        .repository
        .lose(|record| record.contains("ehds-categories"));
    assert_eq!(1, lost, "the one access record");
    assert_eq!(
        (
            Some("degraded".to_owned()),
            Some("record-missing".to_owned())
        ),
        gateway.awaits("degraded", Some("record-missing")).await?
    );
    assert_eq!(
        Some("1".to_owned()),
        gateway.metric("ferrofed_audit_read_back_faulted")?
    );
    Ok(())
}

#[tokio::test]
async fn a_relabelled_record_is_reported_until_it_is_whole_again() -> TestResult {
    let (gateway, _) = ReadingBack::after_one_access().await?;
    gateway
        .repository
        .alter(|record| record.replace(ORIGIN_SYSTEM, "https://example.org/relabelled"));
    assert_eq!(
        (
            Some("degraded".to_owned()),
            Some("record-relabelled".to_owned())
        ),
        gateway
            .awaits("degraded", Some("record-relabelled"))
            .await?
    );
    gateway
        .repository
        .alter(|record| record.replace("https://example.org/relabelled", ORIGIN_SYSTEM));
    assert_eq!(
        (Some("up".to_owned()), None),
        gateway.awaits("up", None).await?,
        "a record found whole again clears its fault"
    );
    Ok(())
}

#[tokio::test]
async fn a_record_kept_for_another_period_is_reported() -> TestResult {
    let (gateway, record) = ReadingBack::after_one_access().await?;
    let ends = details(&record, "ehds-categories", "ehds-retention-ends");
    let [ends] = ends.as_slice() else {
        return Err(format!("one period, got {ends:?}").into());
    };
    let written = format!(r#""valueString":"{ends}""#);
    gateway
        .repository
        .alter(|record| record.replace(&written, r#""valueString":"2027-01-01""#));
    assert_eq!(
        (
            Some("degraded".to_owned()),
            Some("record-period-changed".to_owned())
        ),
        gateway
            .awaits("degraded", Some("record-period-changed"))
            .await?
    );
    Ok(())
}
