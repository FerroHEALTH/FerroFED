<!-- This file describes vendored third-party material; the bytes beside it
     keep their upstream licence, not the licence of this repository. -->

# Provenance: the MyHealth@EU Hospital Discharge Report FHIR IG myhealth.eu.fhir.hdr

Vendored by `scripts/vendor/myhealth-eu.sh`, each artefact pinned by its
URL and the sha256 of its bytes. Never edit a file here: change the pins in
the script and the pin-set digest in docs/VERSIONS.md, and re-run the script.

- Pin-set digest (sha256 over the sorted `mode  file  url  sha256` lines of
  the pins): `2aa5df42a16980527cf4d86b4d5d3ee6311cfc788114b9eb4e2d0721cc9eaa5f`
- Fetched: 2026-12-14, with the User-Agent `ferrofed-vendor (scripts/vendor)`
- Artefacts: 1 committed, 0 cache only, 0 needing
  manual retrieval
- Files in this directory: 1 besides this one, each verbatim as the
  publisher serves it
- Tree digest (sha256 over the sorted per-file `sha256  path` listing,
  `PROVENANCE.md` excluded): `8bc9a3e02a2a98c58c13ab94cb9b28ef02bb9573e80379d94cca50aa831c8028`
- Read by: #1290 (the re-check of decisions A51, A60 to A72, A81 and A102 against
  the MyHealth@EU guides), and the testkit

The MyHealth@EU Hospital Discharge Report service on FHIR, derived from the HL7 Europe Hospital Discharge Report, canonical
`http://fhir.ehdsi.eu/hdr`, committed under CC0-1.0.

## Artefacts

### `myhealth.eu.fhir.hdr-9.2.0.tgz` (committed)

- Source: <https://build-fhir.ehdsi.eu/hdr/package.tgz>
- Version: 9.2.0, CI build (FHIR 4.0.1, 2026-12-10)
- sha256: `3e1c7802d2a390ee2fe8d164221f7913a0faea0aac6550749a7082ab1b4049df`
- Licence: CC0-1.0: the license of the package manifest and of the ImplementationGuide resource
- Note: The CI build https://build-fhir.ehdsi.eu/ serves, the line the family validates against by owner ruling of 2026-11-24 (#1951); not on packages.fhir.org, so a new build fails the pin loudly and scripts/checks/pin-freshness.sh reports it.
