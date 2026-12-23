// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The FerroFED Console: the operator console, a Laravel for Rust app whose
//! pages are Inertia React pages over the gateway's public surface.
//!
//! The console keeps no clinical record and no database. It holds the
//! operator's session and tokens in its own process (`ferrohealth-session`),
//! calls the gateway with the operator's own token ([`gateway`]), and hands
//! each page only what a typed view model lets through ([`views`]).

pub mod about;
pub mod caller;
pub mod config;
pub mod console;
pub mod federation;
pub mod gateway;
pub mod healthcheck;
pub mod http;
pub mod log;
pub mod preferences;
pub mod routes;
pub mod sign_in;
pub mod testing;
pub mod views;
