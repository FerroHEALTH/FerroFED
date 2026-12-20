// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The services the gateway asks besides its nodes, as the Services pages
//! draw them.
//!
//! Read from `GET {base}/operator/dependencies`: each service by its key in
//! the report, with the last state the replica observed on a request it
//! sent and the class of the fault the report names beside it. The gateway
//! sends no probe of its own to a service, so a service no request has
//! reached is not probed. A key names a service, never a patient (§5.4.1,
//! N33). No specification governs the console's model: our own design.

use ferrofed_operator_api::health::DependencyReport;
use serde::Serialize;

use crate::federation::{Service, services};

/// Every service of one report.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Services {
    /// The replica whose observations the states are.
    pub replica: Option<String>,
    /// The services, by key.
    pub services: Vec<Service>,
}

impl From<DependencyReport> for Services {
    fn from(report: DependencyReport) -> Self {
        Self {
            services: services(&report),
            replica: report.replica,
        }
    }
}

/// One service of one report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Observed {
    /// The replica whose observation the state is.
    pub replica: Option<String>,
    /// The service, `None` when the report names no service by the key.
    pub service: Option<Service>,
}

impl Services {
    /// The service whose key is `key`, with the replica that observed it.
    #[must_use]
    pub fn one(self, key: &str) -> Observed {
        Observed {
            service: self.services.into_iter().find(|service| service.key == key),
            replica: self.replica,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Services;
    use crate::federation::Health;
    use ferrofed_operator_api::health::{DependencyReport, Indication, Observed};

    fn report() -> DependencyReport {
        let mut report = DependencyReport {
            replica: Some(String::from("replica-1")),
            resolver: Some(Observed::Up),
            ..DependencyReport::default()
        };
        report
            .endpoints
            .insert(String::from("node-a-pub"), Observed::Down);
        report.bindings.insert(
            String::from("directory"),
            Indication::State(Observed::Degraded),
        );
        report.bindings.insert(
            String::from("directory_fault"),
            Indication::Fault(String::from("registry-invalid")),
        );
        report
    }

    #[test]
    fn a_service_carries_its_fault_and_an_endpoint_is_no_service() {
        let services = Services::from(report());
        assert_eq!(Some("replica-1"), services.replica.as_deref());
        let keys: Vec<&str> = services.services.iter().map(|s| s.key.as_str()).collect();
        assert_eq!(vec!["directory", "resolver"], keys);
        let one = services.one("directory");
        let directory = one.service.expect("the directory is a service");
        assert_eq!(Health::Degraded, directory.health);
        assert_eq!(Some("registry-invalid"), directory.fault.as_deref());
    }

    #[test]
    fn a_key_the_report_does_not_name_is_no_service() {
        let one = Services::from(report()).one("directory_fault");
        assert_eq!(None, one.service);
        assert_eq!(Some("replica-1"), one.replica.as_deref());
    }
}
