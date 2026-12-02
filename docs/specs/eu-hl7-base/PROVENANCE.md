<!-- This file describes vendored third-party material; the bytes beside it
     keep their upstream licence, not the licence of this repository. -->

# Provenance: the HL7 Europe Base and Core FHIR IG hl7.fhir.eu.base

Vendored by `scripts/vendor/eehrxf.sh`, each artefact pinned by its
URL and the sha256 of its bytes. Never edit a file here: change the pins in
the script and the pin-set digest in docs/VERSIONS.md, and re-run the script.

- Pin-set digest (sha256 over the sorted `mode  file  url  sha256` lines of
  the pins): `a53a7ced190198f99dda525adf767d94bdc5dc4f35a1b3698aa4f8af9286038f`
- Fetched: 2026-12-01, with the User-Agent `ferrofed-vendor (scripts/vendor)`
- Artefacts: 2 committed, 0 cache only, 0 needing
  manual retrieval
- Files in this directory: 2 besides this one, each verbatim as the
  publisher serves it
- Tree digest (sha256 over the sorted per-file `sha256  path` listing,
  `PROVENANCE.md` excluded): `f21161ec574a719258af3321723f5e8a63a7416726fa5a2967f4db5b621b8fdf`
- Read by: #683 (the exchange-format proxies the gateway's FHIR face and its
  testkit are held to; the component itself moved to FerroHEALTH/FerroBRIDGE
  with #813)

The European base and core profiles the other HL7 Europe guides build on,
canonical `http://hl7.eu/fhir/base`, at the release and at the
2.0.0-gamma preview HL7 Europe Imaging Report 1.0.0-alpha depends on,
committed under CC0-1.0.

## Artefacts

### `hl7.fhir.eu.base-2.0.1.tgz` (committed)

- Source: <https://packages.fhir.org/hl7.fhir.eu.base/2.0.1>
- Version: 2.0.1 (FHIR 4.0.1, 2026-09-13)
- sha256: `3fb23b64d70656ea809e1ad66d84d5d008400e18424266debf176cb46fba0b4a`
- Licence: CC0-1.0: the license of the package manifest and of the ImplementationGuide resource
- Note: The registry tarball as served, package manifest included; the archive is committed whole so its sha256 stays the pin.

### `hl7.fhir.eu.base-2.0.0-gamma.tgz` (committed)

- Source: <https://hl7.eu/fhir/base/xtehr/package.tgz>
- Version: 2.0.0-gamma (FHIR 4.0.1, 2026-02-25)
- sha256: `5abec3cdb489d0943b17853311af1f47f1b8edcf0b23683580dbe4bc8303d3a3`
- Licence: CC0-1.0: the license of the package manifest and of the ImplementationGuide resource
- Note: The tarball HL7 Europe serves at https://hl7.eu/fhir/base/xtehr/, which the FHIR package registry does not list; the version hl7.fhir.eu.imaging 1.0.0-alpha depends on, so MyHealth@EU Medical Imaging Report 9.1.1 resolves (#2163).
