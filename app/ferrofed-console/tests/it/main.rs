// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The console's integration suite: the sign-in at a test OpenID Provider,
//! the privacy guarantees every answer keeps, and each page over a
//! `wiremock` gateway answering the invented fixtures under
//! `tests/fixtures/gateway/`.
//!
//! The modules carry `#[cfg(test)]`, which an integration test always has, so
//! the test-scoped relaxations of `clippy.toml` reach their helpers too.

#[cfg(test)]
mod audit;
#[cfg(test)]
mod bindings;
#[cfg(test)]
mod consent;
mod credentials;
#[cfg(test)]
mod fixtures;
#[cfg(test)]
mod integrity;
#[cfg(test)]
mod log;
#[cfg(test)]
mod members;
#[cfg(test)]
mod membership;
#[cfg(test)]
mod nodes;
#[cfg(test)]
mod overview;
#[cfg(test)]
mod preferences;
#[cfg(test)]
mod privacy;
#[cfg(test)]
mod queries;
#[cfg(test)]
mod revisions;
#[cfg(test)]
mod self_description;
#[cfg(test)]
mod served;
#[cfg(test)]
mod services;
#[cfg(test)]
mod settings;
#[cfg(test)]
mod sign_in;
#[cfg(test)]
mod stored_queries;
#[cfg(test)]
mod support;
#[cfg(test)]
mod topology;
#[cfg(test)]
mod trust;
