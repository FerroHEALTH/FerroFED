// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! Integration tests through the library run path the binary shares.

mod access;
mod admin_peer;
mod admin_record;
mod admission;
mod aggregate;
#[cfg(feature = "binding-ihe")]
mod ask_all;
#[cfg(feature = "binding-ihe")]
mod audit_repository;
mod auth;
mod banner;
#[cfg(feature = "binding-ihe")]
mod banner_book;
mod base_url;
mod book_tutorial;
mod caller_bindings;
mod canonicals;
mod cli_reference;
mod client_address;
mod collision_clear;
mod completeness;
mod config;
mod config_reference;
mod conformance_run;
mod consent;
mod consent_everywhere;
mod consent_record;
mod consent_withheld;
mod console_routes;
mod contact_point;
mod contribution_write;
mod conveyance;
mod conveyance_ml_dsa;
mod created_ehr_id;
mod credentials;
mod declared;
mod dedup;
mod dedup_write;
mod definition;
mod demographic;
mod deployment_decisions;
mod directive;
mod distinct;
mod e2e;
mod ehr_by_subject;
mod ehr_id_collision;
mod ehr_scope;
mod endpoint_attributes;
mod endpoint_report;
mod errors;
mod facade;
mod feed_audit;
#[cfg(feature = "binding-ihe")]
mod fhir;
mod follow_up;
mod healthcheck;
mod http;
mod hygiene;
mod identity_export;
#[cfg(feature = "binding-ihe")]
mod identity_grant;
mod its_rest_areas;
mod lifecycle;
mod listener_tls;
mod localization;
#[cfg(feature = "binding-ihe")]
mod localizer_audit;
mod localizer_surface;
mod manufacturer;
mod metrics;
#[cfg(feature = "binding-nl")]
mod mitz;
#[cfg(feature = "binding-ihe")]
mod mutual_tls;
mod next_key;
#[cfg(feature = "binding-nl")]
mod nl_gf;
mod no_destination;
mod node_fetch;
mod node_profile;
mod node_times;
#[cfg(feature = "binding-nl")]
mod nvi_nuts;
mod onward;
mod onward_exchange;
mod onward_fapi2;
mod onward_lane;
mod onward_ml_dsa;
mod onward_mtls;
#[cfg(feature = "binding-nl")]
mod onward_nuts;
mod operator;
mod operator_trust;
mod options;
mod order;
mod order_key;
mod outbound;
mod outbound_id;
mod overload;
mod path_ehr_id;
#[cfg(feature = "binding-ihe")]
mod pdqm;
#[cfg(feature = "binding-ihe")]
mod pixm_localizer;
#[cfg(feature = "binding-ihe")]
mod pmir;
mod probed_ehr_id;
mod provenance;
mod public_url;
mod query_get;
mod query_log;
mod query_media;
mod readiness;
mod redb4;
#[cfg(feature = "binding-ihe")]
mod registry_fhir;
#[cfg(feature = "binding-ihe")]
mod registry_mcsd;
mod reload;
mod report;
mod request_log;
#[cfg(feature = "binding-ihe")]
mod resolution;
mod revisions;
mod route_log;
mod routing;
mod routing_log;
mod row_endpoints;
mod run;
mod running;
mod seed_data;
mod shutdown;
mod store;
mod stored;
mod stored_fan_out;
mod stored_location;
mod stored_redistribution;
mod support;
mod targeting;
mod telemetry;
mod template_fan_out;
mod timeouts;
mod traces;
mod track10;
mod transport;
mod troubleshooting;
mod two_records;
mod usage_report;
mod versioned_write;
#[cfg(feature = "binding-ihe")]
mod xcpd;
#[cfg(feature = "binding-ihe")]
mod xcpd_ehdsi;
