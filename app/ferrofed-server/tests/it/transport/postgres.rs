// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The PostgreSQL connections under the encrypted-connection policy.
//!
//! FerroFED's own store (`[store]`) verifies a host on the network under
//! every profile: a connection string to one that does not set
//! `sslmode=verify-full` is refused by `config check`, `serve` and a reload,
//! naming `store.url` and the mode. The revision store's `config.url` keeps
//! the policy of every other credential: under the production profile a
//! connection string to a networked host must set `sslmode=verify-full`,
//! refused at load naming the key and the mode, and under the development
//! profile the connection starts and is named. No specification governs
//! this: our own design.

use std::sync::Arc;

use ferrofed_server::config::error::Error as ConfigError;
use ferrofed_server::config::postgres::TransportFault;
use ferrofed_server::config::transport::{Encryption, ProtectedSite};
use ferrofed_server::reload::ReloadError;
use ferrohealth_config::libpq::{SslMode, TransportError};

use super::{
    Gateway, HTTPS_A, SECRET, TestResult, binary, configuration, document, reported, resolved,
};

/// The site the revision store's connection string is held as.
fn revisions_site() -> ProtectedSite {
    ProtectedSite {
        url_key: String::from("config.url"),
        payload: String::from("the session over config.url"),
        requires: Encryption::Tls,
    }
}

/// The `[config]` table of a shared revision store at `url`, with the admin
/// listener it needs.
fn revisions(url: &str) -> String {
    format!(
        "[metrics]\nlisten = \"127.0.0.1:0\"\n\n\
         [config]\nui = \"managed\"\nbackend = \"postgres\"\nurl = \"{url}\"\n"
    )
}

/// The `[store]` table at `url`.
fn store(url: &str) -> String {
    format!("[store]\nurl = \"{url}\"\n")
}

/// A connection to a networked host with a password and `query` appended.
///
/// `?sslmode=verify-full&sslrootcert=system` verifies the server.
fn networked(query: &str) -> String {
    format!("postgres://ferrofed:{SECRET}@db.example.org:5432/ferrofed{query}")
}

/// Whether `refused` is the transport refusal of `key` for `mode`, `None`
/// when the string names no `sslmode`.
fn unverified(refused: &ConfigError, key: &str, mode: Option<&str>) -> bool {
    matches!(
        refused,
        ConfigError::Database(TransportFault::Judged(TransportError::Unverified { key: named, mode: named_mode }))
            if named == key && named_mode.map(SslMode::as_str) == mode
    )
}

#[test]
fn the_store_short_of_verify_full_to_a_network_host_is_refused_under_every_profile() -> TestResult {
    let dir = tempfile::tempdir()?;
    let pairs = format!("host=db.example.org user=ferrofed password={SECRET} dbname=ferrofed");
    for profile in ["production", "development"] {
        for (url, mode) in [
            (networked(""), None),
            (networked("?sslmode=prefer"), Some("prefer")),
            (networked("?sslmode=disable"), Some("disable")),
            (networked("?sslmode=require"), Some("require")),
            (
                String::from("postgres://ferrofed@db.example.org:5432/ferrofed"),
                None,
            ),
            (pairs.clone(), None),
            (format!("{pairs} sslmode=require"), Some("require")),
        ] {
            let refused = resolved(dir.path(), profile, HTTPS_A, &store(&url))
                .err()
                .ok_or("refused")?;
            let refused = refused
                .downcast_ref::<ConfigError>()
                .ok_or("a configuration refusal")?;
            assert!(
                unverified(refused, "store.url", mode),
                "{profile}: {refused:?}"
            );
            assert!(!refused.to_string().contains(SECRET), "{refused}");
        }
    }
    for url in [
        networked("?sslmode=verify-full&sslrootcert=system"),
        format!("{pairs} sslmode=verify-full sslrootcert=system"),
        format!("postgres://ferrofed:{SECRET}@127.0.0.1:5432/ferrofed?sslmode=disable"),
        String::from("host=/run/postgresql user=ferrofed dbname=ferrofed"),
    ] {
        let settings = resolved(dir.path(), "production", HTTPS_A, &store(&url))?;
        reported(&settings, &[])?;
    }
    Ok(())
}

#[test]
fn config_check_refuses_the_store_naming_its_key_and_never_its_password() -> TestResult {
    let dir = tempfile::tempdir()?;
    let text = configuration(
        "development",
        &document(dir.path(), HTTPS_A)?,
        &store(&networked("?sslmode=prefer")),
    );
    let output = binary(&["config", "check"], &text)?;
    assert_eq!(Some(78), output.status.code());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("store.url"), "{stderr}");
    assert!(stderr.contains("sslmode=prefer"), "{stderr}");
    assert!(stderr.contains("sslmode=verify-full"), "{stderr}");
    assert!(!stderr.contains(SECRET), "{stderr}");
    assert!(!stderr.contains("db.example.org"), "{stderr}");
    Ok(())
}

#[test]
fn a_reload_that_adds_a_store_that_does_not_verify_the_server_is_refused() -> TestResult {
    let gateway = Gateway::start("production")?;
    let running = gateway
        .state
        .federation()
        .ok_or("a registry is configured")?;
    std::fs::write(
        &gateway.config,
        configuration(
            "production",
            &gateway.document,
            &format!("{}\n{}", super::oauth(), store(&networked(""))),
        ),
    )?;

    let refused = gateway
        .reloader
        .reload()
        .err()
        .ok_or("a store the restart would refuse is refused now")?;
    let ReloadError::Config(cause) = &refused else {
        return Err(format!("a configuration refusal: {refused:?}").into());
    };
    assert!(unverified(cause, "store.url", None), "{cause:?}");
    let after = gateway
        .state
        .federation()
        .ok_or("a registry is configured")?;
    assert!(Arc::ptr_eq(&running, &after), "the running registry stays");
    Ok(())
}

#[test]
fn a_revision_store_short_of_verify_full_is_refused_outside_development() -> TestResult {
    let dir = tempfile::tempdir()?;
    for (query, mode) in [
        ("", None),
        ("?sslmode=prefer", Some("prefer")),
        ("?sslmode=disable", Some("disable")),
        ("?sslmode=require", Some("require")),
    ] {
        let refused = resolved(
            dir.path(),
            "production",
            HTTPS_A,
            &revisions(&networked(query)),
        )
        .err()
        .ok_or("refused")?;
        let refused = refused
            .downcast_ref::<ConfigError>()
            .ok_or("a configuration refusal")?;
        assert!(unverified(refused, "config.url", mode), "{refused:?}");
        assert!(!refused.to_string().contains(SECRET), "{refused}");
    }
    let settings = resolved(
        dir.path(),
        "production",
        HTTPS_A,
        &revisions(&networked("?sslmode=verify-full&sslrootcert=system")),
    )?;
    reported(&settings, &[])
}

#[test]
fn the_development_profile_reports_a_revision_store_with_require() -> TestResult {
    let dir = tempfile::tempdir()?;
    let settings = resolved(
        dir.path(),
        "development",
        HTTPS_A,
        &revisions(&networked("?sslmode=require")),
    )?;
    reported(&settings, &[revisions_site()])
}

#[test]
fn the_development_profile_starts_and_names_the_unencrypted_revision_store() -> TestResult {
    let dir = tempfile::tempdir()?;
    let settings = resolved(
        dir.path(),
        "development",
        HTTPS_A,
        &revisions(&networked("")),
    )?;
    reported(&settings, &[revisions_site()])
}
