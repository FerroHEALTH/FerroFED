// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! A TLS 1.3 peer that records the key exchange group each client agrees on.
//!
//! It offers only the groups a test names. It records the groups each
//! client's `ClientHello` offered and the group the two agreed on (RFC 10024,
//! RFC 8446 §4.2.7). A rustls server from 0.23.49 on picks the group by its
//! own rank, a post-quantum group first, then P-384, then X25519 and P-256,
//! whatever order the client gives, so a test shows a client's preference by
//! what it offered. [`KxPeer`] listens on a loopback port with a self-signed
//! certificate for `localhost` generated when it starts, answers each
//! completed handshake `204`, and records the group after its first flight,
//! so a client that then refuses the certificate still shows the group it
//! agreed on.
//! [`KxPeer::start_ml_dsa`] gives it an ML-DSA-65 key (RFC 9881), so a
//! handshake it completes was authenticated with ML-DSA. No specification
//! governs the harness: our own design.

use std::io::{Read as _, Write as _};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use rcgen::{CertificateParams, KeyPair};
use tokio_rustls::rustls::crypto::{CryptoProvider, SupportedKxGroup, aws_lc_rs};
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use tokio_rustls::rustls::server::{Accepted, Acceptor};
use tokio_rustls::rustls::{self, NamedGroup, ServerConfig};

/// The groups a client over the family provider (`ferrohealth-server`'s
/// `tls::provider`) offers, in its order: the hybrid X25519MLKEM768 first,
/// then X25519 ahead of P-384.
pub const FAMILY_OFFER: [NamedGroup; 4] = [
    NamedGroup::X25519MLKEM768,
    NamedGroup::X25519,
    NamedGroup::secp256r1,
    NamedGroup::secp384r1,
];

/// How long [`KxPeer::agreed`] waits for a connection to be recorded, and
/// how long the peer waits on one read or write.
const RECORD_WAIT: Duration = Duration::from_secs(10);

/// Why the peer could not start.
#[derive(Debug, thiserror::Error)]
pub enum PeerError {
    /// The certificate could not be generated.
    #[error("the peer's certificate could not be generated")]
    Certificate(#[from] rcgen::Error),
    /// rustls refused the configuration.
    #[error("rustls refused the peer's configuration")]
    Config(#[from] rustls::Error),
    /// The loopback port could not be bound.
    #[error("the peer could not bind a loopback port")]
    Io(#[from] std::io::Error),
}

/// A TLS 1.3 peer on a loopback port that offers only the groups it was
/// started with.
#[derive(Debug)]
pub struct KxPeer {
    address: SocketAddr,
    certificate: String,
    agreed: Arc<Mutex<Vec<Seen>>>,
    served: Arc<AtomicUsize>,
}

/// What the peer saw of one connection.
#[derive(Debug, Clone)]
struct Seen {
    /// The groups of the `ClientHello`'s `supported_groups` extension, in the
    /// client's order, empty when no `ClientHello` was read.
    offered: Vec<NamedGroup>,
    /// The group agreed on, `None` when none was.
    group: Option<NamedGroup>,
}

impl KxPeer {
    /// Starts a peer that offers `groups`, in that order of preference.
    ///
    /// # Errors
    ///
    /// [`PeerError`] when the certificate, the configuration or the port
    /// cannot be made.
    pub fn start(groups: Vec<&'static dyn SupportedKxGroup>) -> Result<Self, PeerError> {
        let key = KeyPair::generate()?;
        Self::listen(groups, &key)
    }

    /// Starts a peer that offers `groups` and presents a self-signed
    /// ML-DSA-65 certificate (RFC 9881) for `localhost`, signing its
    /// `CertificateVerify` with that key: it speaks TLS 1.3 alone, where the
    /// ML-DSA signature schemes are defined (IANA TLS `SignatureScheme`
    /// 0x0905).
    ///
    /// # Errors
    ///
    /// [`PeerError`] when the certificate, the configuration or the port
    /// cannot be made.
    pub fn start_ml_dsa(groups: Vec<&'static dyn SupportedKxGroup>) -> Result<Self, PeerError> {
        let key = KeyPair::generate_for(&rcgen::PKCS_ML_DSA_65)?;
        Self::listen(groups, &key)
    }

    /// Listens on a loopback port with a self-signed certificate for
    /// `localhost` under `key`, offering `groups`.
    fn listen(
        groups: Vec<&'static dyn SupportedKxGroup>,
        key: &KeyPair,
    ) -> Result<Self, PeerError> {
        let certificate =
            CertificateParams::new(vec![String::from("localhost")])?.self_signed(key)?;
        let provider = CryptoProvider {
            kx_groups: groups,
            ..aws_lc_rs::default_provider()
        };
        let config = Arc::new(
            ServerConfig::builder_with_provider(Arc::new(provider))
                .with_protocol_versions(&[&rustls::version::TLS13])?
                .with_no_client_auth()
                .with_single_cert(
                    vec![CertificateDer::from(certificate.der().to_vec())],
                    PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
                )?,
        );
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        let agreed = Arc::new(Mutex::new(Vec::new()));
        let served = Arc::new(AtomicUsize::new(0));
        let record = Arc::clone(&agreed);
        let count = Arc::clone(&served);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let (seen, completed) = serve(Arc::clone(&config), stream);
                if completed {
                    count.fetch_add(1, Ordering::SeqCst);
                }
                record
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(seen);
            }
        });
        Ok(Self {
            address,
            certificate: certificate.pem(),
            agreed,
            served,
        })
    }

    /// The peer's address.
    #[must_use]
    pub const fn address(&self) -> SocketAddr {
        self.address
    }

    /// The peer's certificate as PEM, for a client to trust.
    #[must_use]
    pub fn certificate(&self) -> &str {
        &self.certificate
    }

    /// How many handshakes the peer completed; a client that refused its
    /// certificate completed none. Read it after [`KxPeer::agreed`] has
    /// seen the connection.
    #[must_use]
    pub fn served(&self) -> usize {
        self.served.load(Ordering::SeqCst)
    }

    /// The group of the `index`th connection, `None` when it agreed on none,
    /// waiting until that connection is recorded.
    ///
    /// # Errors
    ///
    /// The number of connections recorded when the `index`th was not
    /// recorded in time.
    pub fn agreed(&self, index: usize) -> Result<Option<NamedGroup>, usize> {
        self.seen(index).map(|seen| seen.group)
    }

    /// The groups the `index`th connection's `ClientHello` offered, in the
    /// client's order of preference, waiting until that connection is
    /// recorded.
    ///
    /// # Errors
    ///
    /// The number of connections recorded when the `index`th was not
    /// recorded in time.
    pub fn offered(&self, index: usize) -> Result<Vec<NamedGroup>, usize> {
        self.seen(index).map(|seen| seen.offered)
    }

    /// The `index`th recorded connection, waiting until it is recorded.
    fn seen(&self, index: usize) -> Result<Seen, usize> {
        let deadline = Instant::now() + RECORD_WAIT;
        loop {
            let seen = self
                .agreed
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            if let Some(connection) = seen.get(index) {
                return Ok(connection.clone());
            }
            if Instant::now() >= deadline {
                return Err(seen.len());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// Drives one connection and returns what the peer saw of it, with whether
/// the handshake completed; a client that refuses the certificate after the
/// key exchange still yields its group.
fn serve(config: Arc<ServerConfig>, mut stream: TcpStream) -> (Seen, bool) {
    let mut seen = Seen {
        offered: Vec::new(),
        group: None,
    };
    let timeout = Some(RECORD_WAIT);
    if stream.set_read_timeout(timeout).is_err() || stream.set_write_timeout(timeout).is_err() {
        return (seen, false);
    }
    let Some(accepted) = client_hello(&mut stream) else {
        return (seen, false);
    };
    seen.offered = accepted
        .client_hello()
        .named_groups()
        .map_or_default(<[_]>::to_vec);
    let mut connection = match accepted.into_connection(config) {
        Ok(connection) => connection,
        Err((_error, mut alert)) => {
            let _sent = alert.write_all(&mut stream);
            return (seen, false);
        }
    };
    let mut handshake = Ok((0, 0));
    while connection.is_handshaking() && handshake.is_ok() {
        handshake = connection.complete_io(&mut stream);
    }
    seen.group = connection
        .negotiated_key_exchange_group()
        .map(SupportedKxGroup::name);
    let completed = handshake.is_ok();
    if completed {
        let mut tls = rustls::Stream::new(&mut connection, &mut stream);
        let mut request = [0_u8; 4096];
        if tls.read(&mut request).is_ok() {
            let answered = tls
                .write_all(b"HTTP/1.1 204 No Content\r\nconnection: close\r\n\r\n")
                .and_then(|()| tls.flush());
            if answered.is_ok() {
                tls.conn.send_close_notify();
                let _closed = tls.conn.complete_io(tls.sock);
            }
        }
    }
    (seen, completed)
}

/// Reads the connection's `ClientHello`, `None` when the stream ends or
/// carries no valid one before it does.
fn client_hello(stream: &mut TcpStream) -> Option<Accepted> {
    let mut acceptor = Acceptor::default();
    loop {
        match acceptor.read_tls(stream) {
            Ok(0) | Err(_) => return None,
            Ok(_) => {}
        }
        match acceptor.accept() {
            Ok(Some(accepted)) => return Some(accepted),
            Ok(None) => {}
            Err((_error, mut alert)) => {
                let _sent = alert.write_all(stream);
                return None;
            }
        }
    }
}
