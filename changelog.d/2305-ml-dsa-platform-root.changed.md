- The post-quantum inventory scores outbound verification of a chain to no
  configured root as safe on the release targets: on Linux, the only system
  FerroFED releases for, the platform verifier checks it with webpki over
  the provider's algorithms, ML-DSA included (RFC 9881). Tests show a node
  engine verifying, in TLS 1.3, a peer whose every key is ML-DSA-65, both to
  its `trust_roots_without_revocation_file` and to a platform root. The
  macOS verifier refuses ML-DSA and the Windows verifier is untested; neither
  is a release target. The badge reads 18 of 25.
