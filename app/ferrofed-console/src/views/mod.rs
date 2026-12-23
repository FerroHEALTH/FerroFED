// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The typed view models every page's props are built from.
//!
//! A page's props reach the browser, so each view model names exactly what
//! its page shows and nothing the gateway sent beside it: no token, no
//! patient identifier (§5.4.1, N33) and no error body. No specification
//! governs the shape: our own design.

pub mod audit;
pub mod binding;
pub mod consent;
pub mod credentials;
pub mod integrity;
pub mod members;
pub mod node_draft;
pub mod operator;
pub mod overview;
pub mod ownership;
pub mod queries;
pub mod resources;
pub mod revisions;
pub mod routing;
pub mod services;
pub mod settings;
pub mod stored;
pub mod topology;
pub mod trust;
