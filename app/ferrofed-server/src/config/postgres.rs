// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! What FerroFED reads from a PostgreSQL connection string.
//!
//! The transport rule is the family's ([`judge_transport`]): a connection to
//! a host on the network sets `sslmode=verify-full`, and a loopback host or a
//! Unix socket is local. On top of it FerroFED reads what its driver does
//! not: `tokio-postgres` reads `sslmode` as `disable`, `prefer` or `require`
//! and refuses `verify-full` and `sslrootcert`, so both are taken out of the
//! string here, `verify-full` reaching the driver as `require` with a
//! verifier that checks the certificate chain against the `sslrootcert`
//! roots and the host name. No specification governs this: our own design.

use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use ferrofed_identity::profile::Profile;
use ferrohealth_config::libpq::{self, SslMode, TransportError, judge_transport};
use ferrohealth_secret::secret_url::SecretUrl;
use percent_encoding::percent_decode_str;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject;
use tokio_postgres::Config;

/// Where the roots the server's certificate is verified against come from,
/// as `sslrootcert` names them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RootCert {
    /// `sslrootcert=system`: the platform's roots.
    System,
    /// A PEM file of CA certificates.
    File(PathBuf),
}

/// A connection string, read: the driver's configuration with `sslmode` and
/// `sslrootcert` taken out, and those two.
///
/// `Debug` shows the mode and the roots, never the string, which holds a
/// password.
#[derive(Clone)]
pub struct ConnectionString {
    driver: Config,
    mode: SslMode,
    root_cert: Option<RootCert>,
}

/// A connection string that does not read.
///
/// The parser's message is not kept: it may quote a character of the
/// string, which holds a password.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the PostgreSQL connection string does not read")]
pub struct Unreadable;

impl ConnectionString {
    /// Reads `url`, a URL or libpq key/value pairs.
    ///
    /// # Errors
    ///
    /// [`Unreadable`] when `url` does not parse, names an `sslmode` libpq
    /// does not define, or sets `allow` or `verify-ca`, which the driver
    /// cannot keep to.
    pub fn parse(url: &SecretUrl) -> Result<Self, Unreadable> {
        let split = split(url.expose()).ok_or(Unreadable)?;
        let mode = match split.mode.as_deref() {
            None => SslMode::Prefer,
            Some(name) => [
                SslMode::Disable,
                SslMode::Allow,
                SslMode::Prefer,
                SslMode::Require,
                SslMode::VerifyCa,
                SslMode::VerifyFull,
            ]
            .into_iter()
            .find(|mode| mode.as_str() == name)
            .ok_or(Unreadable)?,
        };
        // NOTE: no specification governs this: our own design; rustls verifies a chain whenever it
        // runs, so allow and verify-ca would connect stricter than they say, and are refused.
        let tls = match mode {
            SslMode::Disable => tokio_postgres::config::SslMode::Disable,
            SslMode::Prefer => tokio_postgres::config::SslMode::Prefer,
            SslMode::Require | SslMode::VerifyFull => tokio_postgres::config::SslMode::Require,
            SslMode::Allow | SslMode::VerifyCa => return Err(Unreadable),
        };
        let mut driver = Config::from_str(&split.rest).map_err(|_quoted| Unreadable)?;
        driver.ssl_mode(tls);
        let root_cert = split.root_cert.map(|value| match value.as_str() {
            "system" => RootCert::System,
            _ => RootCert::File(PathBuf::from(value)),
        });
        Ok(Self {
            driver,
            mode,
            root_cert,
        })
    }

    /// The driver's configuration, its `sslmode` set from [`Self::mode`].
    #[must_use]
    pub fn driver(&self) -> &Config {
        &self.driver
    }

    /// The `sslmode` the string sets, `prefer` when it sets none.
    #[must_use]
    pub fn mode(&self) -> SslMode {
        self.mode
    }

    /// The roots `sslrootcert` names, when it is set.
    #[must_use]
    pub fn root_cert(&self) -> Option<&RootCert> {
        self.root_cert.as_ref()
    }
}

impl fmt::Debug for ConnectionString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConnectionString")
            .field("mode", &self.mode)
            .field("root_cert", &self.root_cert)
            .finish_non_exhaustive()
    }
}

/// A PostgreSQL connection the configuration refuses for its transport.
///
/// No variant carries any part of the connection string but the path of
/// its `sslrootcert`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum TransportFault {
    /// The family's transport rule refuses the connection: a host on the
    /// network short of `sslmode=verify-full`, or a string it does not read.
    /// FerroFED has no escape hatch.
    #[error(transparent)]
    Judged(#[from] TransportError),
    /// The connection sets `sslmode=verify-full` and no `sslrootcert`.
    #[error(
        "{key} sets sslmode=verify-full and no sslrootcert; set sslrootcert to a PEM file of the CA certificates, or to system for the platform's roots"
    )]
    NoRootCert {
        /// The key the string was read from.
        key: String,
    },
    /// The file `sslrootcert` names cannot be read or holds no PEM
    /// certificate.
    #[error("the sslrootcert of {key} names {}, which holds no PEM certificate that reads", path.display())]
    RootCert {
        /// The key the string was read from.
        key: String,
        /// The file it names.
        path: PathBuf,
    },
}

/// Holds `url`, read from `key` as `connection`, to the transport rule under
/// `profile`, and its `sslrootcert` under every profile ([`root_cert`]).
///
/// # Errors
///
/// [`TransportFault::Judged`] for what [`judge_transport`] refuses, with no
/// escape hatch, and the errors of [`root_cert`].
pub fn verified(
    key: &str,
    url: &SecretUrl,
    connection: &ConnectionString,
    profile: Profile,
) -> Result<(), TransportFault> {
    root_cert(key, connection)?;
    let profile = match profile {
        Profile::Production => libpq::Profile::Production,
        Profile::Development => libpq::Profile::Development,
    };
    // NOTE: no specification governs this: our own design; FerroFED documents no deployment that
    // needs an unverified connection to a host on the network, so it offers no escape hatch.
    let _verdict = judge_transport(key, url, profile, false)?;
    Ok(())
}

/// Whether `url` reads and holds to [`verified`] under the production
/// profile, for a site that is reported rather than refused.
#[must_use]
pub fn verifies(url: &SecretUrl) -> bool {
    ConnectionString::parse(url)
        .is_ok_and(|connection| verified("", url, &connection, Profile::Production).is_ok())
}

/// Holds the `sslrootcert` of `connection`, read from `key`: set when the
/// mode is `verify-full`, and a file of PEM certificates when it names one.
///
/// # Errors
///
/// [`TransportFault::NoRootCert`] for `verify-full` with no `sslrootcert`,
/// and [`TransportFault::RootCert`] for a file that cannot be read or holds
/// no certificate.
pub fn root_cert(key: &str, connection: &ConnectionString) -> Result<(), TransportFault> {
    match &connection.root_cert {
        None if connection.mode == SslMode::VerifyFull => Err(TransportFault::NoRootCert {
            key: key.to_owned(),
        }),
        None | Some(RootCert::System) => Ok(()),
        Some(RootCert::File(path)) => match read_pem(path) {
            Some(_) => Ok(()),
            None => Err(TransportFault::RootCert {
                key: key.to_owned(),
                path: path.clone(),
            }),
        },
    }
}

/// The PEM text of `path` when it holds at least one certificate and every
/// one reads.
#[must_use]
pub fn read_pem(path: &Path) -> Option<String> {
    // NOTE: no specification governs this: our own design; an unreadable file and one without a
    // certificate are one answer, which the caller names by its key and path.
    let pem = std::fs::read_to_string(path).ok()?;
    let certificates: Result<Vec<CertificateDer<'_>>, _> =
        CertificateDer::pem_slice_iter(pem.as_bytes()).collect();
    certificates
        .is_ok_and(|certificates| !certificates.is_empty())
        .then_some(pem)
}

/// A connection string with `sslmode` and `sslrootcert` taken out.
struct Split {
    /// The string the driver reads.
    rest: String,
    /// The last `sslmode` value, decoded.
    mode: Option<String>,
    /// The last `sslrootcert` value, decoded.
    root_cert: Option<String>,
}

/// Takes `sslmode` and `sslrootcert` out of `text`, a URL or key/value
/// pairs; `None` when the pairs do not tokenize.
fn split(text: &str) -> Option<Split> {
    if text.starts_with("postgres://") || text.starts_with("postgresql://") {
        Some(split_url(text))
    } else {
        split_pairs(text)
    }
}

/// [`split`] for the URL form: the query parameters after the first `?`,
/// each percent-decoded as the driver decodes them.
fn split_url(text: &str) -> Split {
    let (base, query) = text.split_once('?').unwrap_or((text, ""));
    let decoded = |raw: &str| percent_decode_str(raw).decode_utf8_lossy().into_owned();
    let mut split = Split {
        rest: String::new(),
        mode: None,
        root_cert: None,
    };
    let mut kept = Vec::new();
    for parameter in query.split('&').filter(|parameter| !parameter.is_empty()) {
        let (key, value) = parameter.split_once('=').unwrap_or((parameter, ""));
        match decoded(key).as_str() {
            "sslmode" => split.mode = Some(decoded(value)),
            "sslrootcert" => split.root_cert = Some(decoded(value)),
            _ => kept.push(parameter),
        }
    }
    split.rest = if kept.is_empty() {
        base.to_owned()
    } else {
        format!("{base}?{}", kept.join("&"))
    };
    split
}

/// [`split`] for the key/value form, tokenized as libpq does: a keyword, an
/// `=`, and a value, single-quoted or not, with `\` escaping the next
/// character; every pair kept is written back quoted.
fn split_pairs(text: &str) -> Option<Split> {
    let mut split = Split {
        rest: String::new(),
        mode: None,
        root_cert: None,
    };
    let mut kept = Vec::new();
    let mut chars = text.chars().peekable();
    loop {
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        let mut keyword = String::new();
        while let Some(c) = chars.next_if(|c| !c.is_whitespace() && *c != '=') {
            keyword.push(c);
        }
        if keyword.is_empty() {
            break;
        }
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        chars.next_if_eq(&'=')?;
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        let quoted = chars.next_if_eq(&'\'').is_some();
        let mut value = String::new();
        loop {
            match chars.next() {
                None if quoted => return None,
                None => break,
                Some('\'') if quoted => break,
                Some(c) if !quoted && c.is_whitespace() => break,
                Some('\\') => value.extend(chars.next()),
                Some(c) => value.push(c),
            }
        }
        match keyword.as_str() {
            "sslmode" => split.mode = Some(value),
            "sslrootcert" => split.root_cert = Some(value),
            _ => {
                let escaped = value.replace('\\', "\\\\").replace('\'', "\\'");
                kept.push(format!("{keyword}='{escaped}'"));
            }
        }
    }
    split.rest = kept.join(" ");
    Some(split)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use ferrofed_identity::profile::Profile;
    use ferrohealth_config::libpq::{SslMode, TransportError};
    use ferrohealth_secret::secret_url::SecretUrl;

    use super::{ConnectionString, RootCert, TransportFault, Unreadable, verified};

    fn read(text: &str) -> Result<ConnectionString, Unreadable> {
        ConnectionString::parse(&SecretUrl::new(text))
    }

    fn judged(key: &str, text: &str, profile: Profile) -> Result<(), TransportFault> {
        let connection = read(text).expect("the string reads");
        verified(key, &SecretUrl::new(text), &connection, profile)
    }

    #[test]
    fn a_url_and_libpq_pairs_read_and_garbage_does_not() {
        for parsed in [
            "postgres://ferrofed@db.example.org:5432/ferrofed?sslmode=verify-full&sslrootcert=system",
            "host=db.example.org user=ferrofed dbname=ferrofed",
            "host=db.example.org user=ferrofed sslmode=verify-full sslrootcert='/etc/ca dir/ca.pem'",
        ] {
            assert!(read(parsed).is_ok(), "{parsed}");
        }
        for refused in [
            "postgres://ferrofed@host:notaport/db",
            "host='unterminated",
            "host=db.example.org sslmode=verify-everything",
            "postgres://ferrofed@db.example.org/ferrofed?sslmode=verify-ca",
            "host=db.example.org sslmode=allow",
            "host db.example.org",
        ] {
            assert_eq!(Err(Unreadable), read(refused).map(|_| ()), "{refused}");
        }
    }

    #[test]
    fn verify_full_reaches_the_driver_as_require_with_its_roots_and_every_other_key_kept() {
        let url = read(
            "postgres://ferrofed@db.example.org:5432/ferrofed?sslrootcert=%2Fetc%2Fca%20dir%2Fca.pem&application_name=probe&sslmode=verify-full",
        )
        .expect("a verify-full URL reads");
        assert_eq!(SslMode::VerifyFull, url.mode());
        assert_eq!(
            tokio_postgres::config::SslMode::Require,
            url.driver().get_ssl_mode()
        );
        assert_eq!(Some("probe"), url.driver().get_application_name());
        assert_eq!(
            Some(&RootCert::File(PathBuf::from("/etc/ca dir/ca.pem"))),
            url.root_cert()
        );
        let pairs = read(
            "host=db.example.org user=fer\\'rofed password='p a\\'ss' sslmode = verify-full sslrootcert=system",
        )
        .expect("verify-full pairs read");
        assert_eq!(SslMode::VerifyFull, pairs.mode());
        assert_eq!(
            tokio_postgres::config::SslMode::Require,
            pairs.driver().get_ssl_mode()
        );
        assert_eq!(Some("fer'rofed"), pairs.driver().get_user());
        assert_eq!(Some(&b"p a'ss"[..]), pairs.driver().get_password());
        assert_eq!(Some(&RootCert::System), pairs.root_cert());
        let unset = read("postgres://ferrofed@db.example.org/ferrofed").expect("a bare URL reads");
        assert_eq!(SslMode::Prefer, unset.mode());
        assert_eq!(
            tokio_postgres::config::SslMode::Prefer,
            unset.driver().get_ssl_mode()
        );
    }

    #[test]
    fn a_network_host_short_of_verify_full_is_refused_naming_the_key_and_the_mode() {
        for (text, mode) in [
            ("postgres://ferrofed@db.example.org/ferrofed", None),
            (
                "postgres://ferrofed@db.example.org/ferrofed?sslmode=require",
                Some(SslMode::Require),
            ),
            (
                "host=db.example.org sslmode=disable",
                Some(SslMode::Disable),
            ),
            (
                "host=localhost,db.example.org sslmode=require",
                Some(SslMode::Require),
            ),
            (
                "host=localhost hostaddr=192.0.2.1 sslmode=require",
                Some(SslMode::Require),
            ),
        ] {
            assert_eq!(
                Err(TransportFault::Judged(TransportError::Unverified {
                    key: String::from("store.url"),
                    mode,
                })),
                judged("store.url", text, Profile::Production),
                "{text}"
            );
            assert_eq!(
                Ok(()),
                judged("store.url", text, Profile::Development),
                "{text}"
            );
        }
        for accepted in [
            "postgres://ferrofed@db.example.org/ferrofed?sslmode=verify-full&sslrootcert=system",
            "postgres://ferrofed@127.0.0.1:5432/ferrofed?sslmode=disable",
            "postgres://ferrofed@[::1]:5432/ferrofed",
            "postgres://ferrofed@localhost/ferrofed?sslmode=require",
            "postgres://ferrofed@%2Frun%2Fpostgresql/ferrofed",
            "host=/run/postgresql user=ferrofed",
        ] {
            assert_eq!(
                Ok(()),
                judged("store.url", accepted, Profile::Production),
                "{accepted}"
            );
        }
    }

    #[test]
    fn verify_full_needs_sslrootcert_and_a_file_it_names_holds_a_certificate() {
        for profile in [Profile::Production, Profile::Development] {
            assert_eq!(
                Err(TransportFault::NoRootCert {
                    key: String::from("config.url"),
                }),
                judged(
                    "config.url",
                    "host=db.example.org sslmode=verify-full",
                    profile
                )
            );
        }
        let dir = tempfile::tempdir().expect("a temporary directory");
        let empty = dir.path().join("empty.pem");
        std::fs::write(&empty, "no certificate here\n").expect("the fixture is written");
        for path in [empty, dir.path().join("absent.pem")] {
            let text = format!(
                "host=db.example.org sslmode=verify-full sslrootcert='{}'",
                path.display()
            );
            assert_eq!(
                Err(TransportFault::RootCert {
                    key: String::from("config.url"),
                    path: path.clone(),
                }),
                judged("config.url", &text, Profile::Production),
                "{}",
                path.display()
            );
        }
    }

    #[test]
    fn debug_shows_no_part_of_the_string() {
        let connection = read(
            "postgres://ferrofed:CANARY-SECRET@db.example.org/ferrofed?sslmode=verify-full&sslrootcert=system",
        )
        .expect("it reads");
        let shown = format!("{connection:?}");
        assert!(!shown.contains("CANARY-SECRET"), "{shown}");
        assert!(!shown.contains("db.example.org"), "{shown}");
    }
}
