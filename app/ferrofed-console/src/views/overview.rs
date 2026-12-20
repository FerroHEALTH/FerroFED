// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Overview's props, each read on its own.
//!
//! The federation, the open integrity incidents, the deployment, the stored
//! queries and the query figures are read apart, so one that fails is drawn
//! as its failure beside the others.
//!
//! An incident is shown by its kind, its time and the members it names,
//! never by its `ehr_id` or its description, which can carry one.

use ferrofed_operator_api::operator::{
    DeploymentMode, DeploymentReport, IncidentReport, RecordedClear, RecordedIncident,
};
use serde::Serialize;

use crate::federation::Federation;
use crate::gateway::{Failure, GatewayError};
use crate::views::queries::Figures;

/// One part of a page, read on its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum Part<T> {
    /// It read.
    Read {
        /// What it read.
        value: T,
    },
    /// It failed, and the page says how.
    Failed {
        /// How it failed.
        failure: Failure,
    },
}

impl<T> Part<T> {
    /// The part of a read that answered `result`; a failure is logged once,
    /// by its kind and status, under `what`.
    pub fn of<U>(
        what: &'static str,
        result: Result<U, GatewayError>,
        view: impl FnOnce(U) -> T,
    ) -> Self {
        match result {
            Ok(read) => Self::Read { value: view(read) },
            Err(error) => {
                let failure = error.failure();
                tracing::warn!(read = what, kind = ?failure.kind, status = ?failure.status, "a read of the gateway failed");
                Self::Failed { failure }
            }
        }
    }

    /// A second part drawn from what this one read, failed as it failed.
    pub fn view<U>(&self, view: impl FnOnce(&T) -> U) -> Part<U> {
        match self {
            Self::Read { value } => Part::Read { value: view(value) },
            Self::Failed { failure } => Part::Failed {
                failure: failure.clone(),
            },
        }
    }

    /// This part with what it read drawn as `view` draws it.
    pub fn map<U>(self, view: impl FnOnce(T) -> U) -> Part<U> {
        match self {
            Self::Read { value } => Part::Read { value: view(value) },
            Self::Failed { failure } => Part::Failed { failure },
        }
    }
}

/// One open integrity incident.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Incident {
    /// Its kind, such as `EhrIdCollision`, which the page names in words.
    pub kind: String,
    /// When it was emitted, RFC 3339.
    pub at: String,
    /// The members it names, nodes first.
    pub members: Vec<String>,
}

/// The open incidents of one report, newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Incidents {
    /// The open incidents, newest first.
    pub open: Vec<Incident>,
}

impl Incidents {
    /// The open incidents of `report`: an incident reads as resolved once the
    /// operator cleared the `ehr_id` it is about after it was emitted.
    #[must_use]
    pub fn of(report: &IncidentReport) -> Self {
        let open = report
            .recent
            .iter()
            .rev()
            .filter(|recorded| !cleared(recorded, &report.cleared))
            .map(|recorded| Incident {
                kind: recorded.kind.clone(),
                at: recorded.at.clone(),
                members: recorded
                    .nodes
                    .iter()
                    .chain(&recorded.endpoints)
                    .cloned()
                    .collect(),
            })
            .collect();
        Self { open }
    }
}

/// Whether one of `clears` cleared the `ehr_id` `incident` is about at or
/// after the time it was emitted.
fn cleared(incident: &RecordedIncident, clears: &[RecordedClear]) -> bool {
    let Some(ehr_id) = incident.ehr_id.as_deref() else {
        return false;
    };
    // NOTE: no specification governs this: our own design; a time that does not parse
    // proves no clear came after, so the incident stays open.
    let Ok(emitted) = incident.at.parse::<jiff::Timestamp>() else {
        return false;
    };
    clears.iter().any(|clear| {
        clear.ehr_id.as_deref() == Some(ehr_id)
            && clear
                .at
                .parse::<jiff::Timestamp>()
                .is_ok_and(|at| at >= emitted)
    })
}

/// How the gateway is deployed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Deployment {
    /// Whether it runs as a production deployment.
    pub production: bool,
    /// Its version.
    pub version: String,
    /// The replica that answered.
    pub replica: String,
}

impl From<DeploymentReport> for Deployment {
    fn from(report: DeploymentReport) -> Self {
        Self {
            production: report.mode == DeploymentMode::Production,
            version: report.version,
            replica: report.replica,
        }
    }
}

/// The Overview page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    /// The organisations, nodes and services.
    pub federation: Part<Federation>,
    /// The open integrity incidents.
    pub incidents: Part<Incidents>,
    /// How the gateway is deployed.
    pub deployment: Part<Deployment>,
    /// How many stored query versions the gateway holds.
    pub stored_queries: Part<u64>,
    /// The query figures of the last day and the newest queries.
    pub queries: Part<Figures>,
}

#[cfg(test)]
mod tests {
    use super::Incidents;
    use ferrofed_operator_api::operator::{IncidentReport, RecordedClear, RecordedIncident};
    use ferrofed_operator_api::revision::Author;

    fn incident(at: &str, ehr_id: Option<&str>) -> RecordedIncident {
        RecordedIncident {
            sequence: 1,
            kind: String::from("EhrIdCollision"),
            at: at.to_owned(),
            description: String::from("an invented collision"),
            creating_system_id: None,
            ehr_id: ehr_id.map(str::to_owned),
            detection: None,
            endpoints: vec![String::from("endpoint-b")],
            nodes: vec![String::from("node-a")],
        }
    }

    #[test]
    fn an_incident_cleared_after_it_was_emitted_is_not_open() {
        let id = "7f3c0000-0000-4000-8000-000000000001";
        let report = IncidentReport {
            recent: vec![
                incident("2026-12-18T08:00:00Z", Some(id)),
                incident("2026-12-18T10:00:00Z", Some(id)),
            ],
            cleared: vec![RecordedClear {
                at: String::from("2026-12-18T09:00:00Z"),
                ehr_id: Some(id.to_owned()),
                claimants: Vec::new(),
                operator: Author::DevelopmentLoopback,
                reason: String::from("an invented reason"),
            }],
            ..IncidentReport::default()
        };
        let open = Incidents::of(&report).open;
        assert_eq!(1, open.len(), "the incident after the clear stays open");
        assert_eq!("2026-12-18T10:00:00Z", open[0].at);
        assert_eq!(vec!["node-a", "endpoint-b"], open[0].members);
    }
}
