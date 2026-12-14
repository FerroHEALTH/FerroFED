<!-- This file describes vendored third-party material; the bytes beside it
     keep their upstream licence, not the licence of this repository. -->

# Provenance: the IHE Radiology Manifest-based Access to DICOM Imaging Documents profile ihe.rad.mado

Vendored by `scripts/vendor/eehrxf.sh`, each artefact pinned by its
URL and the sha256 of its bytes. Never edit a file here: change the pins in
the script and the pin-set digest in docs/VERSIONS.md, and re-run the script.

- Pin-set digest (sha256 over the sorted `mode  file  url  sha256` lines of
  the pins): `3e4969af7a36aa207879ff51dd8995e29f491082339567b4443e618ab7b4bd2f`
- Fetched: 2026-12-14, with the User-Agent `ferrofed-vendor (scripts/vendor)`
- Artefacts: 1 committed, 0 cache only, 0 needing
  manual retrieval
- Files in this directory: 1 besides this one, each verbatim as the
  publisher serves it
- Tree digest (sha256 over the sorted per-file `sha256  path` listing,
  `PROVENANCE.md` excluded): `560ab841122d5e3726d6bfd7eee5ab39613526f3dca14bab4e2530c5a7ece192`
- Read by: #683 (the exchange-format proxies the gateway's FHIR face and its
  testkit are held to; the component itself moved to FerroHEALTH/FerroBRIDGE
  with #813)

The IHE Radiology Manifest-based Access to DICOM Imaging Documents
profile, canonical `https://profiles.ihe.net/RAD/MADO`, at the version the
MyHealth@EU NCPeH API depends on, committed under CC-BY-4.0, which permits
verbatim redistribution with attribution.

## Artefacts

### `ihe.rad.mado-1.0.0.tgz` (committed)

- Source: <https://packages.fhir.org/ihe.rad.mado/1.0.0>
- Version: 1.0.0 (FHIR 4.0.1, 2026-09-03)
- sha256: `cea2deb688fa23b82d2ff8935b9ae7e64c59d5782d3e809662178ba1e3d506b7`
- Licence: CC-BY-4.0: the license of the package manifest and of the ImplementationGuide resource
- Note: The registry tarball as served, package manifest included; the archive is committed whole so its sha256 stays the pin. The version myhealth.eu.fhir.ncp-api 10.0.0-ci depends on, whose DocumentReference-minimal-myhealtheu carries the MADO body site and modality extensions.
