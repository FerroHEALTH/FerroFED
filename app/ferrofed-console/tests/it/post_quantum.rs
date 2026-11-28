// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The key exchange of the console's client of the gateway: it prefers
//! X25519MLKEM768 (RFC 10024) and agrees on X25519 with a peer that lacks
//! it. The peer's certificate is trusted by no root, so each call ends after
//! the key exchange. The ID Token algorithms of `[oidc]` reach the sign-in's
//! relying party (RFC 9964 §5).

use std::error::Error;
use std::time::Duration;

use ferrofed_console::config::settings::GatewaySettings;
use ferrofed_console::gateway::{AccessToken, Gateway};
use ferrofed_testkit::kx::KxPeer;
use openehr_federation::options::OptionsRoot;
use rustls::NamedGroup;
use rustls::crypto::aws_lc_rs::kx_group;
use secrecy::SecretString;
use url::Url;

/// The group the console's client agreed on with `peer` in one call.
async fn agreed_by_the_console(peer: &KxPeer) -> Result<Option<NamedGroup>, Box<dyn Error>> {
    let gateway = Gateway::new(&GatewaySettings {
        base: Url::parse(&format!("https://localhost:{}/", peer.address().port()))?,
        timeout: Duration::from_secs(10),
    })?;
    let read = gateway
        .report::<OptionsRoot>(&AccessToken::new(SecretString::from("synthetic-token")))
        .await;
    assert!(
        read.is_err(),
        "the peer's certificate is trusted by no root"
    );
    Ok(peer
        .agreed(0)
        .map_err(|seen| format!("the peer recorded {seen} connections"))?)
}

#[tokio::test]
async fn the_console_client_prefers_x25519mlkem768() -> Result<(), Box<dyn Error>> {
    let peer = KxPeer::start(vec![kx_group::X25519, kx_group::X25519MLKEM768])?;
    assert_eq!(
        Some(NamedGroup::X25519MLKEM768),
        agreed_by_the_console(&peer).await?
    );
    Ok(())
}

#[tokio::test]
async fn the_console_client_agrees_on_x25519_with_a_classical_only_peer()
-> Result<(), Box<dyn Error>> {
    let peer = KxPeer::start(vec![kx_group::X25519])?;
    assert_eq!(
        Some(NamedGroup::X25519),
        agreed_by_the_console(&peer).await?
    );
    Ok(())
}

/// The relying party the console's `[oidc]` section at `provider` builds,
/// with the `algorithms` line `algorithms` adds.
async fn relying_party(
    provider: &ferrofed_testkit::console_sign_in::Provider,
    algorithms: &str,
) -> Result<ferrohealth_smart::oidc::RelyingParty, Box<dyn Error>> {
    let uri = provider.uri();
    let text = format!(
        "[session]\nsecure_cookie = false\n\n[oidc]\nissuer = \"{uri}\"\nauthorization_endpoint = \"{uri}/auth\"\ntoken_endpoint = \"{uri}/token\"\njwks_uri = \"{uri}{}\"\nclient_id = \"{}\"\nredirect_uri = \"http://127.0.0.1:3000/auth/callback\"\n{algorithms}",
        ferrofed_testkit::issuer::JWKS_PATH,
        ferrofed_testkit::console_sign_in::CLIENT_ID,
    );
    let settings = ferrofed_console::config::Config::from_sources(
        Some(&text),
        &std::collections::BTreeMap::new(),
    )?
    .resolve()?;
    let oidc = settings.oidc.ok_or("the [oidc] section resolves")?;
    Ok(oidc.checked.relying_party().await?)
}

/// What the test provider answers a sign-in with.
const ANSWER: ferrofed_testkit::console_sign_in::Answer<'static> =
    ferrofed_testkit::console_sign_in::Answer {
        access_token: "synthetic-operator-token",
        name: Some("Synthetic Operator"),
        expires_in: None,
        refresh_token: None,
    };

// NOTE: RFC 9964 §5 names ML-DSA-65; the console's [oidc] algorithms reach the relying party,
// so an ID Token signed with an algorithm the list leaves out is refused.
#[tokio::test]
async fn oidc_algorithms_listing_ml_dsa_alone_refuse_a_classical_id_token()
-> Result<(), Box<dyn Error>> {
    let provider = ferrofed_testkit::console_sign_in::Provider::start().await?;
    let classical = relying_party(&provider, "").await?;
    provider.sign_in(&classical, ANSWER).await?;
    let provider = ferrofed_testkit::console_sign_in::Provider::start().await?;
    let ml_dsa = relying_party(&provider, "algorithms = [\"ML-DSA-65\"]\n").await?;
    let refused = provider
        .sign_in(&ml_dsa, ANSWER)
        .await
        .err()
        .ok_or("an ES256 ID Token is refused under algorithms = [\"ML-DSA-65\"]")?;
    assert_eq!(
        "the ID Token is signed with a key or an algorithm the client does not accept",
        refused.to_string()
    );
    Ok(())
}
