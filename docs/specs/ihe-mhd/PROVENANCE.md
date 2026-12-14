<!-- This file describes vendored third-party material; the bytes beside it
     keep their upstream licence, not the licence of this repository. -->

# Provenance: the IHE Mobile access to Health Documents profile ihe.iti.mhd

Vendored by `scripts/vendor/eehrxf.sh`, each artefact pinned by its
URL and the sha256 of its bytes. Never edit a file here: change the pins in
the script and the pin-set digest in docs/VERSIONS.md, and re-run the script.

- Pin-set digest (sha256 over the sorted `mode  file  url  sha256` lines of
  the pins): `2d6773ed32a892c4592aa89b7ae90875e485231416986fce2e0c8e2ec7f31166`
- Fetched: 2026-12-14, with the User-Agent `ferrofed-vendor (scripts/vendor)`
- Artefacts: 1 committed, 0 cache only, 0 needing
  manual retrieval
- Files in this directory: 1 besides this one, each verbatim as the
  publisher serves it
- Tree digest (sha256 over the sorted per-file `sha256  path` listing,
  `PROVENANCE.md` excluded): `8736f9a5839238193c4f0444b47c39a546ea3322bb5425ca7bec49bbbc2b5b9f`
- Read by: #683 (the exchange-format proxies the gateway's FHIR face and its
  testkit are held to; the component itself moved to FerroHEALTH/FerroBRIDGE
  with #813)

The IHE ITI Mobile access to Health Documents profile, canonical
`https://profiles.ihe.net/ITI/MHD`, at the version the MyHealth@EU NCPeH
API depends on, committed under CC-BY-4.0, which permits verbatim
redistribution with attribution.

## Artefacts

### `ihe.iti.mhd-4.2.3.tgz` (committed)

- Source: <https://packages.fhir.org/ihe.iti.mhd/4.2.3>
- Version: 4.2.3 (FHIR 4.0.1, 2025-10-31)
- sha256: `0a11808dd94c9eac87e4ee56f0f08c2e782f022df9554acf31a3bb64a2624f2e`
- Licence: CC-BY-4.0: the license of the package manifest and of the ImplementationGuide resource
- Note: The registry tarball as served, package manifest included; the archive is committed whole so its sha256 stays the pin. The version myhealth.eu.fhir.ncp-api 10.0.0-ci and ihe.rad.mado 1.0.0 depend on.
