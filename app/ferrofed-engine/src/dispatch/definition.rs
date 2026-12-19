// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! A stored-query definition at a node, distributed or read back (§12.7,
//! N44).
//!
//! The registry's copy is sent with the generated
//! `definition_query_version_store_yaml` (`PUT
//! {base}/v1/definition/query/{name}/{version}`), and the node's copy is read
//! back with `definition_query_version_get` for the drift check. Both are
//! composed by `openehr-its`'s `rest-client` and pass the outbound
//! gate first (§5.4.1, N33). What the node made of the call is one §11.1
//! status, as for a dispatched query, and a `node-error` carries what one
//! does: the node's HTTP status and an excerpt of its message
//! ([`super::reported`], §9.5, §12.6 item 2).

use std::time::Instant;

use http::StatusCode;
use openehr_federation::outcome::{ErrorDetail, Outcome};
use openehr_its::rest::client::{ClientError, Transport, TransportError, path_segment};
use openehr_its::rest::generated::definition::client::{
    DefinitionClient, DefinitionQueryVersionGetOutcome, DefinitionQueryVersionStoreYamlOutcome,
};
use openehr_its::rest::generated::definition::{
    DefinitionQueryVersionGetParams, DefinitionQueryVersionStoreYamlParams,
};
use openehr_its::rest::stored_query::{QualifiedQueryName, QueryVersion, VersionPattern};

use super::gate::Told;
use super::oversized::Oversized;
use super::{Contact, DispatchError, DispatchOptions, NodeClient, cap, classify, dpop, reported};
use crate::trace_context;

/// The query language a distributed definition is stored as, the ITS-REST
/// `query_type`.
const AQL: &str = "AQL";

/// The ITS-REST resource a definition call answers with, which a body that
/// does not decode is named as not being.
const STORED_QUERY: &str = "StoredQuery";

/// One stored-query definition at one version, as the gateway sends it to a
/// node or asks a node for it.
#[derive(Debug, Clone, Copy)]
pub struct DefinitionAt<'a> {
    /// The qualified name, `[{namespace}::]{query-name}`.
    pub name: &'a QualifiedQueryName,
    /// The version, `major.minor.patch`.
    pub version: QueryVersion,
}

/// What a node holds at a definition's name and version.
#[derive(Debug, Clone)]
pub enum NodeCopy {
    /// The node answered `200` with its copy.
    Held {
        /// The AQL of the node's copy.
        aql: String,
        /// The gateway's measurement of the request, in milliseconds.
        latency_ms: u64,
    },
    /// The node answered `404`: it holds no copy.
    Missing {
        /// The gateway's measurement of the request, in milliseconds.
        latency_ms: u64,
    },
    /// The node was asked and gave no copy; the outcome is `offline`,
    /// `time-out` or `node-error`, always with its `error`.
    Failed {
        /// The endpoint outcome.
        outcome: Outcome,
        /// What the request showed of the node.
        contact: Contact,
    },
}

impl NodeCopy {
    /// Returns what the read showed of the node: a copy held is the
    /// node's `200`, and a copy missing its `404`.
    #[must_use]
    pub fn contact(&self) -> Contact {
        match self {
            Self::Held { .. } => Contact::Answered(StatusCode::OK),
            Self::Missing { .. } => Contact::Answered(StatusCode::NOT_FOUND),
            Self::Failed { contact, .. } => *contact,
        }
    }
}

/// What a node made of a call whose answer the gateway keeps nothing of: a
/// definition it was sent to store, or the `OPTIONS` of its service root.
#[derive(Debug, Clone)]
pub struct Stored {
    /// The endpoint outcome: `active` when the node answered `200`.
    pub outcome: Outcome,
    /// What the request showed of the node.
    pub contact: Contact,
}

impl<T: Transport + Clone> NodeClient<T> {
    /// Stores `aql` at the node as `definition` and reports what the node
    /// made of it: `active` when it answered `200`, with the node's own
    /// status beside the outcome.
    ///
    /// # Errors
    ///
    /// Returns [`DispatchError`] when the request could not leave the
    /// gateway: a withheld identifier in it, no credential, or a request the
    /// client runtime refuses to build.
    pub async fn store_definition(
        &self,
        definition: DefinitionAt<'_>,
        aql: &str,
        options: &DispatchOptions,
    ) -> Result<Stored, DispatchError> {
        trace_context::node_request(
            &self.endpoint,
            "definition_query_version_store_yaml",
            self.store_definition_once(definition, aql, options),
            |stored| match stored {
                Ok(stored) => (Some(stored.contact), Some(stored.outcome.status())),
                Err(_unsent) => (Some(Contact::Unsent), None),
            },
        )
        .await
    }

    /// Stores the definition once, as [`NodeClient::store_definition`]
    /// describes.
    async fn store_definition_once(
        &self,
        definition: DefinitionAt<'_>,
        aql: &str,
        options: &DispatchOptions,
    ) -> Result<Stored, DispatchError> {
        self.admit_write(options, false)?;
        self.gate_definition(definition, aql, options)?;
        let params = DefinitionQueryVersionStoreYamlParams {
            qualified_query_name: definition.name.clone(),
            version: VersionPattern::Exact(definition.version),
            query_type: Some(AQL.to_owned()),
            accept: None,
        };
        let started = Instant::now();
        let Ok(_slot) = self.slot(options.deadline()).await else {
            return Ok(Stored {
                outcome: cap::capped_outcome(classify::elapsed_ms(started)),
                contact: Contact::Capped,
            });
        };
        let client = self.client_for(options);
        let answer = DefinitionClient::new(&client)
            .with_options(self.call(options)?)
            .definition_query_version_store_yaml(&params, aql)
            .await;
        let latency_ms = classify::elapsed_ms(started);
        match answer {
            Ok(DefinitionQueryVersionStoreYamlOutcome::Ok { .. }) => Ok(Stored {
                outcome: Outcome::Active { latency_ms },
                contact: Contact::Answered(StatusCode::OK),
            }),
            Ok(DefinitionQueryVersionStoreYamlOutcome::BadRequest { body }) => Ok(node_error(
                (latency_ms, StatusCode::BAD_REQUEST),
                reported::answered(StatusCode::BAD_REQUEST, &body, options.withheld()),
            )),
            Ok(DefinitionQueryVersionStoreYamlOutcome::Conflict { body }) => Ok(node_error(
                (latency_ms, StatusCode::CONFLICT),
                reported::answered(StatusCode::CONFLICT, &body, options.withheld()),
            )),
            Err(error) => self.answerless(error, (latency_ms, STORED_QUERY), options),
        }
    }

    /// Asks the node for its copy of `definition`.
    ///
    /// # Errors
    ///
    /// Returns [`DispatchError`] when the request could not leave the
    /// gateway: a withheld identifier in it, no credential, or a request the
    /// client runtime refuses to build.
    pub async fn read_definition(
        &self,
        definition: DefinitionAt<'_>,
        options: &DispatchOptions,
    ) -> Result<NodeCopy, DispatchError> {
        trace_context::node_request(
            &self.endpoint,
            "definition_query_version_get",
            self.read_definition_once(definition, options),
            |copy| match copy {
                Ok(copy) => (Some(copy.contact()), None),
                Err(_unsent) => (Some(Contact::Unsent), None),
            },
        )
        .await
    }

    /// Reads the node's copy once, as [`NodeClient::read_definition`]
    /// describes.
    async fn read_definition_once(
        &self,
        definition: DefinitionAt<'_>,
        options: &DispatchOptions,
    ) -> Result<NodeCopy, DispatchError> {
        self.gate_definition(definition, "", options)?;
        let params = DefinitionQueryVersionGetParams {
            qualified_query_name: definition.name.clone(),
            version: VersionPattern::Exact(definition.version),
            accept: None,
        };
        let started = Instant::now();
        let Ok(_slot) = self.slot(options.deadline()).await else {
            return Ok(NodeCopy::Failed {
                outcome: cap::capped_outcome(classify::elapsed_ms(started)),
                contact: Contact::Capped,
            });
        };
        let client = self.client_for(options);
        let answer = DefinitionClient::new(&client)
            .with_options(self.call(options)?)
            .definition_query_version_get(&params)
            .await;
        let latency_ms = classify::elapsed_ms(started);
        match answer {
            Ok(DefinitionQueryVersionGetOutcome::Ok { body, .. }) => Ok(NodeCopy::Held {
                aql: body.q,
                latency_ms,
            }),
            Ok(DefinitionQueryVersionGetOutcome::NotFound { .. }) => {
                Ok(NodeCopy::Missing { latency_ms })
            }
            Err(error) => self
                .answerless(error, (latency_ms, STORED_QUERY), options)
                .map(|Stored { outcome, contact }| NodeCopy::Failed { outcome, contact }),
        }
    }

    /// The `openehr-its` call options of `options`.
    pub(super) fn call(
        &self,
        options: &DispatchOptions,
    ) -> Result<openehr_its::rest::client::CallOptions, DispatchError> {
        options
            .call_options(&self.endpoint)
            .map_err(|error| DispatchError::of_options(&self.endpoint, error))
    }

    /// The outcome of a call that reached no documented answer, carrying the
    /// node's status and an excerpt of its message with no identifier of
    /// `options` withholds, or the gateway-side error when nothing left; a
    /// body that does not decode is named as no ITS-REST `expected`.
    pub(super) fn answerless(
        &self,
        error: ClientError,
        (latency_ms, expected): (u64, &str),
        options: &DispatchOptions,
    ) -> Result<Stored, DispatchError> {
        let withheld = options.withheld();
        if let Some(over) = Oversized::of_client_error(&error) {
            return Ok(node_error(
                (latency_ms, over.status()),
                ErrorDetail::Text(over.to_string()),
            ));
        }
        // A deadline or a missing proof after a nonce challenge ends a call whose request left.
        let unanswered = if dpop::sent_before(&error) {
            Contact::Silent
        } else {
            Contact::Unsent
        };
        let failed = |message: String| ErrorDetail::Text(message);
        let late = || Outcome::TimeOut {
            latency_ms,
            error: failed("no answer before the deadline".to_owned()),
        };
        match error {
            ClientError::DeadlineElapsed { .. } => Ok(Stored {
                outcome: late(),
                contact: unanswered,
            }),
            ClientError::Transport {
                source: TransportError::Timeout { .. },
                ..
            } => Ok(Stored {
                outcome: late(),
                contact: Contact::Silent,
            }),
            ClientError::Transport {
                source: TransportError::Send { .. },
                ..
            } => Ok(Stored {
                outcome: Outcome::Offline {
                    latency_ms,
                    error: failed("the node could not be reached".to_owned()),
                },
                contact: Contact::Silent,
            }),
            ClientError::Unauthorized { body, .. } => Ok(node_error(
                (latency_ms, StatusCode::UNAUTHORIZED),
                reported::said(
                    format!(
                        "the node refused the gateway's onward credentials with {}",
                        StatusCode::UNAUTHORIZED
                    ),
                    &body,
                    withheld,
                ),
            )),
            ClientError::Forbidden { body, .. } => Ok(node_error(
                (latency_ms, StatusCode::FORBIDDEN),
                reported::answered(StatusCode::FORBIDDEN, &body, withheld),
            )),
            ClientError::ServiceFailure { status, body, .. }
            | ClientError::UndocumentedStatus { status, body, .. } => Ok(node_error(
                (latency_ms, status),
                reported::answered(status, &body, withheld),
            )),
            ClientError::Body { status, .. } => Ok(node_error(
                (latency_ms, status),
                failed(format!(
                    "the node answered {status} with a body that is not an ITS-REST {expected}"
                )),
            )),
            ClientError::Credentials { source, .. } => Ok(Stored {
                outcome: Outcome::NodeError {
                    latency_ms,
                    error: reported::unauthenticated(&source, &self.endpoint, options.request_id()),
                },
                contact: Contact::Unsent,
            }),
            ClientError::DpopProof { source, .. } => Ok(Stored {
                outcome: Outcome::NodeError {
                    latency_ms,
                    error: reported::unproven(
                        &source,
                        &self.endpoint,
                        options.request_id(),
                        unanswered.sent(),
                    ),
                },
                contact: unanswered,
            }),
            other => Err(DispatchError::Compose {
                endpoint: self.endpoint.clone(),
                source: Box::new(other),
            }),
        }
    }

    /// The outbound gate over a definition request: its path and the AQL it
    /// carries (§5.4.1, N33).
    fn gate_definition(
        &self,
        definition: DefinitionAt<'_>,
        aql: &str,
        options: &DispatchOptions,
    ) -> Result<(), DispatchError> {
        let path = |base: &str| {
            format!(
                "{}/definition/query/{}/{}",
                base.trim_end_matches('/'),
                path_segment(&definition.name.to_string()),
                path_segment(&definition.version.to_string())
            )
        };
        let told = Told {
            aql,
            scope: None,
            paging: &[],
        };
        // NOTE: SMART on openEHR master08 §Resource Scopes: a definition is no EHR's data, so
        // it is composed for no ehr_id and a confined conveyance is never sent with it.
        self.gate_told(None, options, &told, path)
    }
}

/// The `node-error` of a node that answered `status`, carrying `error`.
fn node_error((latency_ms, status): (u64, StatusCode), error: ErrorDetail) -> Stored {
    Stored {
        outcome: Outcome::NodeError { latency_ms, error },
        contact: Contact::Answered(status),
    }
}
