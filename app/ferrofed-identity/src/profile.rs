// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The deployment profile a server configuration declares.

#![cfg_attr(
    feature = "schema",
    expect(
        clippy::disallowed_types,
        reason = "the `schema` feature's schemars derive expands to serde_json::Map"
    )
)]

use serde::{Deserialize, Serialize};

/// The deployment profile a server configuration declares.
///
/// [`Profile::Development`] relaxes the checks a deployment that serves real
/// requests must pass, such as cleartext to a loopback address; it admits
/// no patient index (no specification governs this: our own design).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum Profile {
    /// A deployment that serves real requests.
    Production,
    /// A deployment explicitly marked for development and testing.
    Development,
}
