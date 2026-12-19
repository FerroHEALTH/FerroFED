// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The node's service root asked for its `OPTIONS`, the operator's probe of
//! a member.
//!
//! The request is the generated ITS-REST `options` (`OPTIONS {base}/v1/`),
//! composed by `openehr-its`'s `rest-client`, and passes the outbound gate
//! first (§5.4.1, N33). It carries no AQL, no EHR and no identifier of a
//! patient. What the node made of it is one §11.1 status, read as a
//! definition call's is ([`Stored`]). No specification governs the probe:
//! our own design.

use std::time::Instant;

use http::StatusCode;
use openehr_federation::outcome::Outcome;
use openehr_its::rest::client::Transport;
use openehr_its::rest::generated::system::OptionsParams;
use openehr_its::rest::generated::system::client::{OptionsOutcome, SystemClient};

use super::definition::Stored;
use super::gate::Told;
use super::{Contact, DispatchError, DispatchOptions, NodeClient, cap, classify};
use crate::trace_context;

/// The ITS-REST resource the service root answers with, which a body that
/// does not decode is named as not being.
const OPTIONS: &str = "Options";

impl<T: Transport + Clone> NodeClient<T> {
    /// Asks the node for the `OPTIONS` of its service root and reports what
    /// the node made of it: `active` when it answered `200` with an ITS-REST
    /// `Options`, with the node's own status beside the outcome.
    ///
    /// # Errors
    ///
    /// Returns [`DispatchError`] when the request could not leave the
    /// gateway: a withheld identifier in it, no credential, or a request the
    /// client runtime refuses to build.
    pub async fn ask_options(&self, options: &DispatchOptions) -> Result<Stored, DispatchError> {
        trace_context::node_request(
            &self.endpoint,
            "options",
            self.ask_options_once(options),
            |asked| match asked {
                Ok(asked) => (Some(asked.contact), Some(asked.outcome.status())),
                Err(_unsent) => (Some(Contact::Unsent), None),
            },
        )
        .await
    }

    /// Asks once, as [`NodeClient::ask_options`] describes.
    async fn ask_options_once(&self, options: &DispatchOptions) -> Result<Stored, DispatchError> {
        let told = Told {
            aql: "",
            scope: None,
            paging: &[],
        };
        // NOTE: SMART on openEHR master08 §Resource Scopes: the service root is no EHR's data,
        // so the request is composed for no ehr_id and a confined conveyance is never sent.
        self.gate_told(None, options, &told, |base| {
            format!("{}/", base.trim_end_matches('/'))
        })?;
        let started = Instant::now();
        let Ok(_slot) = self.slot(options.deadline()).await else {
            return Ok(Stored {
                outcome: cap::capped_outcome(classify::elapsed_ms(started)),
                contact: Contact::Capped,
            });
        };
        let client = self.client_for(options);
        let answer = SystemClient::new(&client)
            .with_options(self.call(options)?)
            .options(&OptionsParams { accept: None })
            .await;
        let latency_ms = classify::elapsed_ms(started);
        match answer {
            Ok(OptionsOutcome::Ok { .. }) => Ok(Stored {
                outcome: Outcome::Active { latency_ms },
                contact: Contact::Answered(StatusCode::OK),
            }),
            Err(error) => self.answerless(error, (latency_ms, OPTIONS), options),
        }
    }
}
