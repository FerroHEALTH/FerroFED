<!-- SPDX-FileCopyrightText: Cadasto B.V. -->
<!-- SPDX-License-Identifier: BUSL-1.1 -->

# Post-quantum inventory

This page lists every cryptographic use in FerroFED, its console and its
release workflows, the algorithm each uses, and whether it resists a
cryptographically relevant quantum computer. The machine-readable copy is
`conformance/post-quantum.tsv`: after its `#` comment lines, one row per use
with five tab-separated columns: `use`, `algorithm`, `safe` (`yes` or `no`),
`pq_standard` (the standard that defines the post-quantum form; for a use
whose algorithm another party chooses, whose choice it is and the text that
gives it to them; or `no standard yet`) and `location`. Every change that
adds, removes or changes a cryptographic use updates the file in the same
pull request, and
`scripts/checks/post-quantum.sh --update` rewrites the table below and the
README badge from it. CI fails when the table, the badge or a location named
in the file disagrees with the tree.

## The sources

- **NIST IR 8547 (final):** ECDSA, EdDSA and RSA signatures (§4.1.1) and
  ECDH, DH and RSA key establishment (§4.1.2) are deprecated after 2030 and
  disallowed after 2035. Symmetric primitives with at least 128 bits of
  classical security, AES-128 and up, SHA-256 and HMAC-SHA-256 among them,
  stay (§4.1.3). FIPS 203, 204 and 205 define ML-KEM, ML-DSA and SLH-DSA.
- **The EU coordinated implementation roadmap (NIS Cooperation Group,
  v1.1):** a use case is high-risk when its confidentiality must hold for 10
  years or more, which health data needs, and high-risk use cases complete
  the transition by 31.12.2030 (§4.2). After 2030 they use no
  quantum-vulnerable public-key mechanism stand-alone, and standardised
  hybrid solutions are recommended (§4.1).
- **RFC 10024:** the TLS 1.3 hybrid group X25519MLKEM768 (codepoint 0x11EC),
  within the hybrid design of RFC 9954.
- **RFC 9964:** ML-DSA for JOSE and COSE. **RFC 9881:** ML-DSA in X.509.
  **RFC 9980:** post-quantum OpenPGP.

A row is `safe` when every key it depends on is established or verified by a
post-quantum or hybrid mechanism, or when it is a symmetric primitive at 128
bits or more. A row whose post-quantum form has no standard yet, or whose
algorithm another party chooses, counts as not safe.

The badge counts the safe rows of the rows a post-quantum standard covers,
by the family rule (#2052): a row leaves the denominator only when no
published post-quantum standard exists for its mechanism, or when a third
party runs the mechanism and offers no post-quantum form FerroFED could
choose. Such a row reads exactly `no standard yet` in `pq_standard`, with
the reason, naming the third party, in parentheses in its location. A row
whose algorithm the operator or a peer chooses among forms FerroFED offers
(an ML-DSA certificate, key or issuer algorithm) stays counted.

## What FerroFED does

The gateway, admin and console listeners come from `ferrohealth-server`,
whose provider offers X25519MLKEM768 first in the TLS 1.3 key exchange, then
X25519, P-256 and P-384 for a peer that lacks the hybrid group. The PostgreSQL
store takes that provider, and both binaries install it as the rustls
process default before they build a client, so every other rustls user in
FerroFED offers the same order: the clients FerroFED builds itself (the node engines, the
Nuts grant, the conformance run and the console's client of the gateway),
the PostgreSQL store, and the family clients built through
`ferrohealth-server` and `ferrohealth-smart`.

The server picks the group. A rustls server from 0.23.49 on picks by
`NamedGroup::rank`, whatever order the client lists: a post-quantum group
first, then P-384, P-521 and X448, then X25519 and P-256, in TLS 1.2 as in
TLS 1.3. So FerroFED's listeners agree on X25519MLKEM768 with every client
that offers it, and each client FerroFED builds agrees on X25519MLKEM768
with every peer that supports it. With a peer that lacks the hybrid, the
classical group is the peer's choice: P-384 from a rustls peer that
supports it, which is no weaker than X25519. Tests show each client
FerroFED builds itself offering X25519MLKEM768, X25519, P-256 and P-384 in
that order, recorded from its ClientHello, and agreeing on X25519MLKEM768
with a peer that offers it beside X25519, on X25519 with a peer that offers
only that, and on P-384 with a classical peer that offers P-384.

The key exchange protects what a session carries against an attacker who
records it now and decrypts it later, the risk the roadmap gives first
place. A listener or client whose `min_version` lowers the minimum to TLS
1.2 keeps the classical exchange for a TLS 1.2 peer, since RFC 10024 defines
the hybrid groups for TLS 1.3 alone; the option stays because eHDSI
Cryptographic Algorithms 9.0.0 §3 requires at least TLS 1.2 in the eHDSI
trust model. The certificate signatures that authenticate a peer are the
operator's choice, so they are scored by certificate and by root: an ML-DSA
certificate (RFC 9881) authenticates in TLS 1.3 on the listeners, as a
client identity, and on an outbound chain to a root of `trust_roots_file`
or `trust_roots_without_revocation_file`, which `ferrohealth-server`
verifies with webpki on every operating system; any other certificate is
classical. A chain to no configured root is the platform verifier's, so
that row is scored on the release targets: on Linux, the only system
FerroFED releases for, rustls-platform-verifier verifies it with webpki over
the same provider, ML-DSA included; the macOS verifier refuses ML-DSA and no
test shows the Windows verifier taking it, and neither is a release target.
Tests hold a node engine verifying, in TLS 1.3, a peer whose
every key is ML-DSA-65, once with its root in
`trust_roots_without_revocation_file` and once, on Linux, with its root in
the platform store (`SSL_CERT_FILE`, in a child process) and no root
configured, so each passing handshake was authenticated with ML-DSA; a
child whose store holds another ML-DSA root is refused. The JOSE signatures
take ML-DSA (RFC 9964) per peer, as each peer supports it, so each such use
has a safe row for an ML-DSA peer and an unsafe row for a classical one:
an issuer whose `algorithms` list ML-DSA alone has its access tokens
verified post-quantum, and so does `[auth.dpop]` with ML-DSA `algorithms`;
an `oauth` grant whose `private_key_file` or `dpop_key_file` holds an
ML-DSA key signs its client assertions or its `DPoP` proofs with it, and the
JWK Set publishes the assertion key; and `[signing] ml_dsa_key_file`
publishes an ML-DSA key that signs the caller token of each node whose
`[credentials."<endpoint id>"]` sets `conveyance_ml_dsa`. The Nuts grants
stay classical, since no Nuts RFC defines ML-DSA. The XCPD exchange
carries a SAML 2.0 XUA assertion its issuer signed, which FerroFED neither
signs nor verifies, so the inventory has no row for it; eHDSI Cryptographic
Algorithms 9.0.0 §4.1 gives that signature as rsa-sha256. The console sign-in
verifies ML-DSA ID Tokens when its `[oidc] algorithms` list them. The document
tokens FerroFED signs and verifies itself are ML-DSA-65, under a key every
replica derives from `fhir.id_key`. The document list's attachment hash is
SHA-1 because FHIR R4 `Attachment.hash` defines it so, as a hash "not
intended to support digital signatures"; SHA-1 is below the 128-bit floor of
§4.1.3, so the row counts as not safe. The release workflows sign with what
their services choose: GitHub issues the Trusted Publishing token crates.io
accepts and signs it with RS256, and Sigstore's client signs each provenance
and SBOM attestation with an ECDSA P-256 key, so both rows stay classical
until those services move.

## The inventory

| Use | Algorithm | Safe | Post-quantum standard | Location |
|---|---|---|---|---|
| TLS 1.3 key exchange of the gateway and admin listeners | X25519MLKEM768 with a client that offers it; with one that does not, the classical group rustls 0.23.49 ranks highest of those both sides support: P-384, then X25519 or P-256 | yes | RFC 10024 | `ferrohealth-server tls, app/ferrofed-server/src/command/serve.rs, app/ferrofed-server/src/admin.rs` |
| TLS 1.3 key exchange of the clients FerroFED builds: the node engines, the Nuts grant, the conformance run and the console's client of the gateway | X25519MLKEM768 offered first, then X25519, P-256 and P-384; a peer without the hybrid chooses among those, a rustls 0.23.49 server by its rank, P-384 first (the ferrohealth-server tls::provider, the process default command::run installs) | yes | RFC 10024 | `app/ferrofed-server/src/onward.rs (node_transport, transport), app/ferrofed-server/src/federation/build.rs, app/ferrofed-server/src/binding/nl/nuts.rs (http_client), app/ferrofed-server/src/conformance/client.rs, app/ferrofed-console/src/gateway/mod.rs, app/ferrofed-server/src/command/mod.rs, app/ferrofed-console/src/console.rs` |
| TLS 1.3 key exchange of the family clients: the identity services, the audit repository, the terminology server, the OpenID Provider, the OTLP export, the FerroPULSE usage report (TLS 1.3 alone since ferrohealth-usage-report 0.8.0) and the CRL and OCSP sources of the revocation check (since ferrohealth-server 0.16.2, pinned at 0.16.3) | X25519MLKEM768 offered first, then X25519, P-256 and P-384; a peer without the hybrid chooses among those, a rustls 0.23.49 server by its rank, P-384 first | yes | RFC 10024 | `ferrohealth-server tls_client, ferrohealth-smart client, app/ferrofed-server/src/config/tls.rs, app/ferrofed-identity/src/outbound.rs, app/ferrofed-server/src/config/ihe/audit_repository.rs, ferrohealth-server revocation, ferrohealth-usage-report reporter` |
| TLS 1.3 key exchange of the PostgreSQL store | X25519MLKEM768 offered first, then X25519, P-256 and P-384; a peer without the hybrid chooses among those, a rustls 0.23.49 server by its rank, P-384 first (the ferrohealth-server tls::provider) | yes | RFC 10024 | `app/ferrofed-server/src/store/connection.rs (client_config)` |
| TLS 1.2 key exchange where min_version lowers the minimum, on a listener, an outbound table or [usage_report] | ECDHE over X25519, P-256 or P-384, a listener choosing by the rustls 0.23.49 rank, P-384 first | no | no standard yet | `ferrohealth-usage-report section (min_version), ferrohealth-server tls (protocol_versions) (no post-quantum key exchange exists or will be specified for TLS 1.2: the TLS working group works on TLS 1.3 and later alone (RFC 9851 §2) and RFC 10024 defines the hybrid groups for TLS 1.3; eHDSI Cryptographic Algorithms 9.0.0 §3 keeps TLS 1.2 in the trust model)` |
| TLS certificate authentication by an ML-DSA certificate: the listeners, the client identities FerroFED presents, and an outbound chain to a root of trust_roots_file or trust_roots_without_revocation_file | ML-DSA-44, ML-DSA-65 or ML-DSA-87 in TLS 1.3, an outbound chain verified by webpki on every operating system through the PlatformTls of ferrohealth-server 0.14, with CRLs and OCSP answers an ML-DSA key signs under trust_roots_file | yes | RFC 9881; draft-ietf-tls-mldsa-06 (IANA TLS SignatureScheme 0x0904 to 0x0906) | `ferrohealth-server tls, ferrohealth-server tls_client, app/ferrofed-server/src/onward.rs (transport), app/ferrofed-server/src/binding/ihe/audit/mod.rs, app/ferrofed-server/src/revocation.rs` |
| TLS certificate authentication by any other certificate | ECDSA, RSA or Ed25519, as the operator's certificates hold | no | the operator's: the certificates it configures for the listeners and the client identities, and the peers' it reaches (RFC 8446 §4.4.2.2) | `ferrohealth-server tls, ferrohealth-server tls_client` |
| Outbound certificate verification of a chain to no configured root | ML-DSA-44, ML-DSA-65 or ML-DSA-87 chains in TLS 1.3 on the release targets: on Linux, glibc and musl, rustls-platform-verifier 0.7 verifies with webpki over the provider's algorithms, ML-DSA included; macOS, whose verifier refuses ML-DSA (FerroHEALTH/FerroSYS#470), and Windows, whose verifier no test shows taking it, are not release targets | yes | RFC 9881; draft-ietf-tls-mldsa-06 (IANA TLS SignatureScheme 0x0904 to 0x0906) | `ferrohealth-server tls_client, app/ferrofed-server/src/onward.rs (transport; test an_engine_with_no_configured_root_verifies_an_ml_dsa_chain_to_a_platform_root), .github/workflows/release.yml (x86_64 and aarch64 unknown-linux-gnu and unknown-linux-musl)` |
| TLS record protection | AES-128-GCM, AES-256-GCM, ChaCha20-Poly1305 | yes | NIST IR 8547 4.1.3 | `ferrohealth-server tls` |
| Access token verification, an issuer whose algorithms list ML-DSA alone | ML-DSA-44, ML-DSA-65, ML-DSA-87 | yes | RFC 9964 | `ferrohealth-smart resource, app/ferrofed-server/src/auth/verify.rs` |
| Access token verification, an issuer at its default algorithms or listing a classical one | RS256, RS384, PS256, PS384, ES256, ES384 | no | RFC 9964 | `ferrohealth-smart resource, app/ferrofed-server/src/auth/verify.rs` |
| DPoP proof verification, [auth.dpop] algorithms listing ML-DSA alone | ML-DSA-44, ML-DSA-65, ML-DSA-87 | yes | RFC 9964 | `ferrohealth-smart sender proof, app/ferrofed-server/src/auth/verify.rs` |
| DPoP proof verification, [auth.dpop] at its default algorithms or listing a classical one | RS256, RS384, PS256, PS384, ES256, ES384 | no | RFC 9964 | `ferrohealth-smart sender proof, app/ferrofed-server/src/auth/verify.rs` |
| Client assertions FerroFED signs (private_key_jwt, FAPI 2.0) with an ML-DSA private_key_file | ML-DSA-44, ML-DSA-65 or ML-DSA-87 | yes | RFC 9964 | `ferrohealth-smart client assertion, app/ferrofed-server/src/config/oauth.rs, app/ferrofed-server/src/jwks.rs` |
| Client assertions FerroFED signs (private_key_jwt, FAPI 2.0) with an EC private_key_file | ES256 or ES384 | no | RFC 9964 | `ferrohealth-smart client assertion, app/ferrofed-server/src/config/secrets.rs, app/ferrofed-server/src/config/oauth.rs, app/ferrofed-server/src/jwks.rs` |
| The caller token FerroFED signs for a node whose credentials set conveyance_ml_dsa | ML-DSA-44, ML-DSA-65 or ML-DSA-87, under signing.ml_dsa_key_file | yes | RFC 9964 | `app/ferrofed-engine/src/conveyance/signer.rs, app/ferrofed-server/src/conveyed.rs, app/ferrofed-server/src/config/secrets.rs` |
| The caller token FerroFED signs for every other node | ES256 or ES384 | no | RFC 9964 | `app/ferrofed-engine/src/conveyance/mod.rs` |
| DPoP proofs FerroFED signs with an ML-DSA dpop_key_file | ML-DSA-44, ML-DSA-65 or ML-DSA-87 | yes | RFC 9964 | `ferrohealth-smart client dpop, app/ferrofed-engine/src/dispatch/dpop.rs` |
| DPoP proofs FerroFED signs with an EC dpop_key_file | ES256 or ES384 | no | RFC 9964 | `ferrohealth-smart client dpop, app/ferrofed-engine/src/dispatch/dpop.rs` |
| Nuts grants FerroFED signs | ES256 or ES384 | no | no standard yet | `app/ferrofed-engine/src/onward/grant/nl/nuts.rs, app/ferrofed-server/src/config/nl/nuts.rs (the Nuts network runs the grant: the RFC021 grant is signed with the holder's DID key and RFC003 §4.2.1 lists PS256 to ES512; no Nuts RFC defines ML-DSA)` |
| Signed Binary tokens of the document list | ML-DSA-65, under a key derived from fhir.id_key | yes | RFC 9964 | `app/ferrofed-server/src/fhir/binary.rs, app/ferrofed-server/src/ids.rs` |
| Console sign-in ID token verification, [oidc] algorithms listing ML-DSA alone | ML-DSA-44, ML-DSA-65, ML-DSA-87 | yes | RFC 9964 | `ferrohealth-session config, ferrohealth-smart oidc, app/ferrofed-console/src/config/mod.rs` |
| Console sign-in ID token verification, [oidc] at its default algorithms or listing a classical one | RS256, RS384, RS512, PS256, PS384, PS512, ES256, ES384, EdDSA | no | RFC 9964 | `ferrohealth-session config, ferrohealth-smart oidc, app/ferrofed-console/src/config/mod.rs` |
| Patient and document ids of the FHIR face, and identifier sealing | HMAC-SHA-256, AES-256-GCM, HKDF-SHA-256 | yes | NIST IR 8547 4.1.3 | `app/ferrofed-server/src/ids.rs` |
| Caller references in the security log | HMAC-SHA-256 | yes | NIST IR 8547 4.1.3 | `app/ferrofed-server/src/auth/reference.rs` |
| TRC patient pseudonyms | HMAC-SHA-256 | yes | NIST IR 8547 4.1.3 | `app/ferrofed-server/src/facade/trc.rs` |
| Document list attachment hashes | SHA-1, as FHIR R4 Attachment.hash defines | no | no standard yet | `app/ferrofed-server/src/fhir/list.rs (HL7 FHIR R4 fixes the algorithm: Attachment.hash is the SHA-1 of the data in base64 and is not intended to support digital signatures)` |
| Basic password hashing | Argon2id | yes | NIST IR 8547 4.1.3 | `ferrohealth-smart basic, app/ferrofed-server/src/config/auth` |
| crates.io publishing | Trusted Publishing (OIDC token from GitHub, RS256) | no | no standard yet | `.github/workflows/publish-crates.yml (GitHub runs the OIDC issuer of Trusted Publishing and lists RS256 alone as id_token_signing_alg_values_supported (checked 2026-12-01); it offers no ML-DSA (RFC 9964))` |
| Release provenance and SBOM attestations | Sigstore attestation (ECDSA P-256) | no | no standard yet | `.github/workflows/release-build.yml, .github/workflows/release-image.yml, .github/workflows/release-console.yml (Sigstore runs the signing; its algorithm registry marks ML-DSA-44 to ML-DSA-87 not operational within Sigstore (checked 2026-12-01))` |
