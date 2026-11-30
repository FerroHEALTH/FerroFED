<!-- This file describes vendored third-party material; the bytes beside it
     keep their upstream licence, not the licence of this repository. -->

# Provenance: the MyHealth@EU Hospital Discharge Report FHIR IG myhealth.eu.fhir.hdr

Vendored by `scripts/vendor/myhealth-eu.sh`, each artefact pinned by its
URL and the sha256 of its bytes. Never edit a file here: change the pins in
the script and the pin-set digest in docs/VERSIONS.md, and re-run the script.

- Pin-set digest (sha256 over the sorted `mode  file  url  sha256` lines of
  the pins): `eb6bd93fa5de6bc8e6df3b0435118f5a25bf9413244f0be9d10c699687fdf8ef`
- Fetched: 2026-11-30, with the User-Agent `ferrofed-vendor (scripts/vendor)`
- Artefacts: 1 committed, 0 cache only, 0 needing
  manual retrieval
- Files in this directory: 1 besides this one, each verbatim as the
  publisher serves it
- Tree digest (sha256 over the sorted per-file `sha256  path` listing,
  `PROVENANCE.md` excluded): `9740845db8c82f8fe53ed5f3e01f467c067513c4c4946fe86e9760ee9895455f`
- Read by: #1290 (the re-check of decisions A51, A60 to A72, A81 and A102 against
  the MyHealth@EU guides), and the testkit

The MyHealth@EU Hospital Discharge Report service on FHIR, derived from the HL7 Europe Hospital Discharge Report, canonical
`http://fhir.ehdsi.eu/hdr`, committed under CC0-1.0.

## Artefacts

### `myhealth.eu.fhir.hdr-9.2.0.tgz` (committed)

- Source: <https://build-fhir.ehdsi.eu/hdr/package.tgz>
- Version: 9.2.0, CI build (FHIR 4.0.1, 2026-11-25)
- sha256: `f41a42d80ea01be9d89e8a4582f741e1dee14641fdd3b9fbb3d26e6b5905f8b0`
- Licence: CC0-1.0: the license of the package manifest and of the ImplementationGuide resource
- Note: The CI build https://build-fhir.ehdsi.eu/ serves, the line the family validates against by owner ruling of 2026-11-24 (#1951); not on packages.fhir.org, so a new build fails the pin loudly and scripts/checks/pin-freshness.sh reports it.
