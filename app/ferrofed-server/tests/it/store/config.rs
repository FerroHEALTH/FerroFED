// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! `[store]` as written and resolved, and the boot refusals of a
//! configuration that needs it and sets none. No specification governs the
//! store or its configuration: our own design.

use std::collections::BTreeMap;
use std::error::Error;
use std::path::Path;
use std::time::Duration;

use ferrofed_server::config::Config;
use ferrofed_server::config::error::Error as ConfigError;
use ferrofed_server::config::postgres::TransportFault;
use ferrofed_server::config::settings::Settings;
use ferrofed_server::config::store::{MAX_CONNECTIONS, StoreFault};
use ferrohealth_config::libpq::{SslMode, TransportError};
use ferrohealth_secret::file::SecretError;

use crate::run::binary;

/// A synthetic password the redaction checks look for, which no output may
/// show.
const STORE_PASSWORD: &str = "synthetic-store-pw-4q8";

type TestResult = Result<(), Box<dyn Error>>;

/// A connection string to a host on the network, with [`STORE_PASSWORD`]
/// and `query` appended.
fn url(query: &str) -> String {
    format!("postgres://ferrofed:{STORE_PASSWORD}@db.example.org:5432/ferrofed{query}")
}

/// A trusted contact-point issuer with its `[[federation.contact_point]]`.
const CONTACT_POINT: &str = "[auth]\n\n[auth.issuer.ncp]\nissuer = \"https://ncp.example.test\"\nkind = \"federation\"\naudience = [\"urn:example:gateway\"]\nsender_constraint = \"required\"\n\n[auth.issuer.ncp.federation]\ncontact_point = true\nmapping = \"ehdsi\"\ncountries = [\"LU\"]\nfields.\"professional.country_code\" = [{ constant = \"LU\" }]\nfields.\"professional.issuing_authority_name\" = [{ constant = \"pa\" }]\nfields.\"provider.issuing_authority_name\" = [{ constant = \"ha\" }]\n\n[[federation.contact_point]]\nissuer = \"https://ncp.example.test\"\n";

/// A stored-query registry on the `postgres` backend, over a registry
/// document in `dir`.
fn postgres_backend(dir: &Path) -> Result<String, Box<dyn Error>> {
    let document = dir.join("registry.toml");
    std::fs::write(
        &document,
        crate::facade::registry("http://a.invalid", "http://b.invalid", ""),
    )?;
    let document = toml::Value::String(document.display().to_string());
    Ok(format!(
        "[registry]\ndocument = {document}\n\n[federation]\nid = \"example-federation\"\n\
         node_selection = \"ask-all\"\n\n[stored_queries]\nbackend = \"postgres\"\n{}",
        crate::support::audit_toml()
    ))
}

/// What `text` resolves to.
fn resolved(text: &str) -> Result<Result<Settings, ConfigError>, Box<dyn Error>> {
    Ok(Config::from_sources(Some(text), &BTreeMap::new())?.resolve())
}

/// The settings of a `[store]` table holding `lines`.
fn store(lines: &str) -> Result<Result<Settings, ConfigError>, Box<dyn Error>> {
    resolved(&format!("[store]\n{lines}\n"))
}

#[test]
fn a_contact_point_issuer_without_the_store_is_refused_naming_both() -> TestResult {
    let refused = resolved(CONTACT_POINT)?.err().ok_or("refused")?;
    assert!(
        matches!(&refused, ConfigError::Store(StoreFault::Required { key }) if key == "federation.contact_point[0]"),
        "{refused:?}"
    );
    let text = refused.to_string();
    assert!(
        text.contains("federation.contact_point[0]") && text.contains("[store]"),
        "{text}"
    );
    let settings = resolved(&format!(
        "{}\n{CONTACT_POINT}",
        crate::support::store_table()
    ))??;
    assert!(settings.store.is_some(), "it resolves beside [store]");
    Ok(())
}

#[test]
fn the_postgres_backend_without_the_store_is_refused_naming_both() -> TestResult {
    let dir = tempfile::tempdir()?;
    let text = postgres_backend(dir.path())?;
    let refused = resolved(&text)?.err().ok_or("refused")?;
    assert!(
        matches!(&refused, ConfigError::Store(StoreFault::Required { key }) if key == "stored_queries.backend"),
        "{refused:?}"
    );
    let line = refused.to_string();
    assert!(
        line.contains("stored_queries.backend") && line.contains("[store]"),
        "{line}"
    );
    let settings = resolved(&format!("{text}\n{}", crate::support::store_table()))??;
    assert!(settings.store.is_some(), "it resolves beside [store]");
    Ok(())
}

#[test]
fn a_deployment_without_a_contact_point_or_the_postgres_backend_needs_no_store() -> TestResult {
    let dir = tempfile::tempdir()?;
    let document = dir.path().join("registry.toml");
    std::fs::write(
        &document,
        crate::facade::registry("http://a.invalid", "http://b.invalid", ""),
    )?;
    let stored = toml::Value::String(dir.path().join("q.redb").display().to_string());
    let document = toml::Value::String(document.display().to_string());
    for text in [
        String::from("profile = \"production\"\n"),
        format!(
            "[registry]\ndocument = {document}\n\n[federation]\nid = \"example-federation\"\n\
             node_selection = \"ask-all\"\n\n[stored_queries]\npath = {stored}\n{}",
            crate::support::audit_toml()
        ),
    ] {
        let settings = resolved(&text)??;
        assert!(settings.store.is_none(), "{text}");
    }
    Ok(())
}

#[test]
fn the_serve_and_check_jobs_refuse_a_contact_point_without_the_store_by_name() -> TestResult {
    for job in [&["serve"][..], &["config", "check"][..]] {
        let output = binary(job, CONTACT_POINT)?;
        let stderr = String::from_utf8(output.stderr)?;
        assert_eq!(
            Some(78),
            output.status.code(),
            "{job:?}: EX_CONFIG: {stderr}"
        );
        assert!(
            stderr.contains("federation.contact_point[0]") && stderr.contains("[store]"),
            "{job:?}: {stderr}"
        );
    }
    Ok(())
}

#[test]
fn a_store_short_of_verify_full_to_a_network_host_is_refused_under_every_profile_naming_the_key()
-> TestResult {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("url");
    std::fs::write(&file, format!("{}\n", url("?sslmode=prefer")))?;
    let file = toml::Value::String(file.display().to_string());
    for profile in ["production", "development"] {
        for (lines, key, mode) in [
            (format!("url = \"{}\"", url("")), "store.url", None),
            (
                format!("url = \"{}\"", url("?sslmode=disable")),
                "store.url",
                Some("disable"),
            ),
            (
                format!("url = \"{}\"", url("?sslmode=prefer")),
                "store.url",
                Some("prefer"),
            ),
            (
                format!("url = \"{}\"", url("?sslmode=require")),
                "store.url",
                Some("require"),
            ),
            (
                format!("url_file = {file}"),
                "store.url_file",
                Some("prefer"),
            ),
        ] {
            let text = format!("profile = \"{profile}\"\n\n[store]\n{lines}\n");
            let refused = resolved(&text)?.err().ok_or("refused")?;
            assert!(
                matches!(
                    &refused,
                    ConfigError::Database(TransportFault::Judged(TransportError::Unverified { key: named, mode: named_mode }))
                        if named == key && named_mode.map(SslMode::as_str) == mode
                ),
                "{profile} {lines}: {refused:?}"
            );
            let line = refused.to_string();
            let named = mode.map_or_else(
                || String::from("no sslmode"),
                |mode| format!("sslmode={mode}"),
            );
            assert!(line.contains(&named), "{line}");
            assert!(line.contains("sslmode=verify-full"), "{line}");
            assert!(!line.contains(STORE_PASSWORD), "{line}");
        }
        for local in [
            "host=/run/postgresql user=ferrofed",
            "postgres://ferrofed@127.0.0.1:5432/ferrofed?sslmode=disable",
        ] {
            let text = format!("profile = \"{profile}\"\n\n[store]\nurl = \"{local}\"\n");
            assert!(resolved(&text)?.is_ok(), "{profile} {local}");
        }
    }
    let refused = store(&format!("url = \"{}\"", url("?sslmode=verify-full")))?
        .err()
        .ok_or("refused")?;
    assert!(
        matches!(&refused, ConfigError::Database(TransportFault::NoRootCert { key }) if key == "store.url"),
        "{refused:?}"
    );
    Ok(())
}

#[test]
fn the_url_reads_inline_or_from_its_file_and_is_never_shown() -> TestResult {
    let dir = tempfile::tempdir()?;
    let required = url("?sslmode=verify-full&sslrootcert=system");
    let secret = dir.path().join("url");
    std::fs::write(&secret, format!("{required}\n"))?;
    let secret = toml::Value::String(secret.display().to_string());
    for lines in [
        format!("url = \"{required}\""),
        format!("url_file = {secret}"),
    ] {
        let config = Config::from_sources(Some(&format!("[store]\n{lines}\n")), &BTreeMap::new())?;
        assert!(!format!("{config:?}").contains(STORE_PASSWORD), "{lines}");
        let settings = config.resolve()?;
        let held = settings.store.as_ref().ok_or("resolved")?;
        assert_eq!(required, held.url.expose(), "trimmed");
        assert!(
            !format!("{settings:?}").contains(STORE_PASSWORD),
            "Debug redacts"
        );
        assert_eq!(4, held.max_connections.get());
        assert_eq!(Duration::from_secs(10), held.timeout);
        assert_eq!(Duration::from_secs(60), held.sweep_interval);
    }
    let refused = store(&format!("url = \"{required}\"\nurl_file = {secret}"))?
        .err()
        .ok_or("refused")?;
    assert!(
        matches!(&refused, ConfigError::SecretFile(SecretError::Both { key }) if key == "store.url"),
        "{refused:?}"
    );
    let refused = store("max_connections = 2")?.err().ok_or("refused")?;
    assert!(
        matches!(&refused, ConfigError::Missing { key } if key == "store.url"),
        "{refused:?}"
    );
    Ok(())
}

#[test]
fn an_unparsable_url_is_refused_without_quoting_it() -> TestResult {
    let refused = store(&format!(
        "url = \"postgres://u:{STORE_PASSWORD}@h:port/d?sslmode=verify-full\""
    ))?
    .err()
    .ok_or("refused")?;
    assert!(
        matches!(&refused, ConfigError::Store(StoreFault::Url { key }) if key == "store.url"),
        "{refused:?}"
    );
    assert!(!refused.to_string().contains(STORE_PASSWORD), "{refused}");
    assert!(
        !format!("{refused:?}").contains(STORE_PASSWORD),
        "{refused:?}"
    );
    Ok(())
}

#[test]
fn the_bounds_and_the_sslrootcert_are_held_to_their_rules() -> TestResult {
    let dir = tempfile::tempdir()?;
    let base = format!(
        "url = \"{}\"",
        url("?sslmode=verify-full&sslrootcert=system")
    );
    let too_many = MAX_CONNECTIONS + 1;
    for count in [0, too_many] {
        let refused = store(&format!("{base}\nmax_connections = {count}"))?
            .err()
            .ok_or("refused")?;
        assert!(
            matches!(&refused, ConfigError::Store(StoreFault::Connections { value }) if *value == count),
            "{refused:?}"
        );
    }
    for key in ["timeout", "sweep_interval"] {
        let refused = store(&format!("{base}\n{key} = '0s'"))?
            .err()
            .ok_or("refused")?;
        assert!(
            matches!(&refused, ConfigError::Zero { key: named } if *named == format!("store.{key}")),
            "{refused:?}"
        );
    }
    let rooted = |path: &Path| {
        format!(
            "url = \"{}\"",
            url(&format!(
                "?sslmode=verify-full&sslrootcert={}",
                path.display()
            ))
        )
    };
    let empty = dir.path().join("empty.pem");
    std::fs::write(&empty, "no certificate here\n")?;
    for unread in [empty, dir.path().join("missing.pem")] {
        let refused = store(&rooted(&unread))?.err().ok_or("refused")?;
        assert!(
            matches!(
                &refused,
                ConfigError::Database(TransportFault::RootCert { key, path })
                    if key == "store.url" && *path == unread
            ),
            "{refused:?}"
        );
        assert!(!refused.to_string().contains(STORE_PASSWORD), "{refused}");
    }
    let certificates = ferrofed_testkit::listener::ListenerCertificates::generate()?;
    let ca = dir.path().join("ca.pem");
    std::fs::write(&ca, certificates.ca())?;
    let settings = store(&format!(
        "{}\nmax_connections = {MAX_CONNECTIONS}\ntimeout = '2500ms'\nsweep_interval = '5s'",
        rooted(&ca)
    ))??;
    let held = settings.store.ok_or("resolved")?;
    let removed = Config::from_sources(
        Some(&format!(
            "[store]\n{base}\nca_file = {}\n",
            toml::Value::String(ca.display().to_string())
        )),
        &BTreeMap::new(),
    );
    let refused = removed.err().ok_or("store.ca_file is refused at load")?;
    assert!(
        matches!(&refused, ConfigError::Retired(keys)
            if keys.removals().iter().any(|removal| removal.key() == "store.ca_file"
                && removal.replacement().is_some_and(|by| by.contains("sslrootcert")))),
        "store.ca_file is refused naming sslrootcert: {refused:?}"
    );
    assert_eq!(MAX_CONNECTIONS, held.max_connections.get());
    assert_eq!(Duration::from_millis(2500), held.timeout);
    assert_eq!(Duration::from_secs(5), held.sweep_interval);
    let unknown = Config::from_sources(
        Some(&format!("[store]\n{base}\npool = 3\n")),
        &BTreeMap::new(),
    );
    assert!(
        unknown.as_ref().err().and_then(crate::support::refused_key) == Some("store.pool"),
        "an unknown key is refused at its key: {unknown:?}"
    );
    Ok(())
}
