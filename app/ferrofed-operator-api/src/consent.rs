// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The record of the Step-1 consent pre-filter's decisions a replica made,
//! as the operator surface lists them: `GET {base}/operator/consent`.
//!
//! A record names the request by the gateway's own request id, the caller by
//! its client and its purposes of use, and each member the decision touched
//! by its node id (N27a). It keeps no patient identifier and nothing of the
//! requester's token beyond the client (§5.4.1, N33). The pre-filter answers
//! allow or deny per member and gives no reason, so a record carries none.
//! No specification governs the record: our own design.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::operator::{Page, PageRequest};

/// What the pre-filter's denials did to one request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConsentOutcome {
    /// Every candidate was denied, so no member is asked about the patient.
    Refused,
    /// Some candidates were denied and the others are asked.
    Excluded,
    /// The denials were set aside for an emergency purpose, so every
    /// candidate is asked and each node decides (N26, N27).
    Emergency,
}

impl ConsentOutcome {
    /// Every outcome, in the order a summary counts them.
    pub const ALL: [Self; 3] = [Self::Refused, Self::Excluded, Self::Emergency];

    /// The outcome as the wire spells it, the value the `outcome` filter
    /// takes.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Refused => "refused",
            Self::Excluded => "excluded",
            Self::Emergency => "emergency",
        }
    }
}

/// One decision of the pre-filter that denied a member.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsentRecord {
    /// The gateway's own request id, which the query record shares.
    pub query_id: String,
    /// When the pre-filter decided, RFC 3339.
    pub at: String,
    /// The client the verified caller used (`client_id`).
    pub client: Option<String>,
    /// The codes of the purposes of use the caller's token declares.
    pub purposes: Vec<String>,
    /// What the denials did to the request.
    pub outcome: ConsentOutcome,
    /// The members denied, or for an emergency the members whose denial was
    /// set aside, by node id.
    pub nodes: Vec<String>,
    /// How many candidates the pre-filter was asked about.
    pub candidates: u64,
}

/// The figures of the pre-filter's decisions in the last 24 hours.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsentSummary {
    /// How many times the pre-filter was asked about a request's candidates.
    pub decisions: u64,
    /// How many decisions came to each outcome, every outcome listed.
    pub outcomes: BTreeMap<ConsentOutcome, u64>,
    /// How many members were denied and never sent a request.
    pub nodes_excluded: u64,
    /// How many of the kept records name each client, every client the
    /// `client` filter finds a record of.
    pub clients: BTreeMap<String, u64>,
}

/// The query string of `GET {base}/operator/consent`: a page and a filter,
/// each member optional.
// NOTE: no specification governs this: our own design; the members are flat, because a
// flattened page would read its numbers from a query string as text and refuse them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConsentListRequest {
    /// How many records to skip.
    pub offset: u64,
    /// How many records to answer, at most [`MAX_PAGE`](crate::operator::MAX_PAGE).
    pub limit: u64,
    /// Only records of this outcome.
    pub outcome: Option<ConsentOutcome>,
    /// Only records whose query id holds this text.
    pub search: Option<String>,
    /// Only records of this client.
    pub client: Option<String>,
}

impl Default for ConsentListRequest {
    fn default() -> Self {
        let page = PageRequest::default();
        Self {
            offset: page.offset,
            limit: page.limit,
            outcome: None,
            search: None,
            client: None,
        }
    }
}

impl ConsentListRequest {
    /// The page the request asks for.
    #[must_use]
    pub const fn page(&self) -> PageRequest {
        PageRequest {
            offset: self.offset,
            limit: self.limit,
        }
    }

    /// Whether `record` is listed under the request's filter.
    #[must_use]
    pub fn admits(&self, record: &ConsentRecord) -> bool {
        let outcome = self.outcome.is_none_or(|outcome| record.outcome == outcome);
        let search = self
            .search
            .as_deref()
            .filter(|text| !text.is_empty())
            .is_none_or(|text| record.query_id.contains(text));
        let client = self
            .client
            .as_deref()
            .filter(|client| !client.is_empty())
            .is_none_or(|client| record.client.as_deref() == Some(client));
        outcome && search && client
    }
}

/// The body of `GET {base}/operator/consent`: one page of the records,
/// newest first, and the figures of the last 24 hours.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsentDecisions {
    /// The page of records the filter admits.
    #[serde(flatten)]
    pub page: Page<ConsentRecord>,
    /// The figures of every decision of the last 24 hours, unfiltered.
    pub summary: ConsentSummary,
}

#[cfg(test)]
mod tests {
    use super::{ConsentListRequest, ConsentOutcome, ConsentRecord};

    fn record(query_id: &str, client: &str, outcome: ConsentOutcome) -> ConsentRecord {
        ConsentRecord {
            query_id: query_id.to_owned(),
            at: String::new(),
            client: Some(client.to_owned()),
            purposes: Vec::new(),
            outcome,
            nodes: vec!["node-b".to_owned()],
            candidates: 2,
        }
    }

    #[test]
    fn the_filter_admits_by_outcome_query_id_and_client() {
        let refused = record("q-1", "epd", ConsentOutcome::Refused);
        let excluded = record("q-2", "ncp", ConsentOutcome::Excluded);
        let by_outcome = ConsentListRequest {
            outcome: Some(ConsentOutcome::Refused),
            ..ConsentListRequest::default()
        };
        assert!(by_outcome.admits(&refused));
        assert!(!by_outcome.admits(&excluded));
        let by_search = ConsentListRequest {
            search: Some("q-2".to_owned()),
            ..ConsentListRequest::default()
        };
        assert!(by_search.admits(&excluded));
        assert!(!by_search.admits(&refused));
        let by_client = ConsentListRequest {
            client: Some("epd".to_owned()),
            ..ConsentListRequest::default()
        };
        assert!(by_client.admits(&refused));
        assert!(!by_client.admits(&excluded));
        assert!(ConsentListRequest::default().admits(&excluded));
    }

    #[test]
    fn an_outcome_is_spelled_as_the_filter_takes_it() {
        for outcome in ConsentOutcome::ALL {
            assert_eq!(
                format!("\"{}\"", outcome.as_str()),
                serde_json::to_string(&outcome).expect("an outcome serializes")
            );
        }
    }
}
