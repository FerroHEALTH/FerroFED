<!-- This file describes vendored third-party material; the bytes beside it
     keep their upstream licence, not the licence of this repository. -->

# Provenance: the MyHealth@EU NCPeH API implementation guide and OpenNCP

Vendored by `scripts/vendor/eu.sh`, each artefact pinned by its
URL and the sha256 of its bytes. Never edit a file here: change the pins in
the script and the pin-set digest in docs/VERSIONS.md, and re-run the script.

- Pin-set digest (sha256 over the sorted `mode  file  url  sha256` lines of
  the pins): `fea448a8ecaac68a07b1f879faa4e209cefbf9a4d4ce47a0615401db8a42cfce`
- Fetched: 2026-12-14, with the User-Agent `ferrofed-vendor (scripts/vendor)`
- Artefacts: 4 committed, 2 cache only, 0 needing
  manual retrieval
- Files in this directory: 4 besides this one, each verbatim as the
  publisher serves it
- Tree digest (sha256 over the sorted per-file `sha256  path` listing,
  `PROVENANCE.md` excluded): `fe319fa343adf539d099654d00d62d7280533a78a9b1557f7be94889964537b7`
- Read by: #488 (the country research into identity resolution,
  localization, consent, addressing and authentication to nodes) and
  #1290 (the re-check of decisions A66 to A72), and the testkit

The FHIR package of the NCPeH API implementation guide at its current
build, 10.0.0-ci, and three of its rendered pages (the home page, Patient
Identification and Document Retrieval), all CC0-1.0; the index of the
MyHealth@EU FHIR guides, kept in the cache only; and the OpenNCP v10.1.0
source, the reference NCPeH, pinned by tag and commit and kept in the cache
as evidence only. scripts/checks/pin-freshness.sh reads the version the
build URL serves.

## Artefacts

### `myhealth.eu.fhir.ncp-api-10.0.0-ci.tgz` (committed)

- Source: <https://build-fhir.ehdsi.eu/ncp-api/package.tgz>
- Version: 10.0.0-ci (ci-build, draft, 2026-12-10)
- sha256: `b93193e2285693d051dcbc39dc433e76c25ca7c78a96a4a9e9b58fc420294f7a`
- Licence: CC0-1.0: the license of the package manifest and of the ImplementationGuide resource
- Note: Not on packages.fhir.org; the URL serves the current build (package.json says notForPublication: true), so a new build fails the pin loudly. https://fhir.ehdsi.eu/ncp-api/package.tgz still serves 9.1.0 of 2026-05-05 (sha256 a9284da494a0402758d912791cac8aa17270bfb27983e9e21e1be23b061817ad, read 2026-10-24); 9.1.1-ci added the study and image retrieval and the vaccination history; 10.0.0-ci moves the imaging body site and modality to IHE MADO 1.0.0 and adds the Bundle, Immunization and MedicationRequest searches. Source: https://code.europa.eu/ehdsi/hl7-fhir-ig/ncp-api.

### `fhir-ehdsi-index.html` (cache only, not redistributed)

- Source: <https://fhir.ehdsi.eu/>
- Version: as served on 2026-10-04
- sha256: `bc56387f605073238333db88a455d6db028d6bc36cba2625e83e1ae001cb2f0d`
- Licence: No licence statement on the page
- Not redistributed: the script fetches it into `.vendor-cache/ehdsi/`, which git
  ignores; this repository carries none of its content.
- Note: The index of the MyHealth@EU FHIR implementation guides; a live page. Each guide it lists is vendored by scripts/vendor/myhealth-eu.sh or scripts/vendor/eehrxf.sh.

### `ehdsi-ncp-api-sequence-pat.html` (committed)

- Source: <https://build-fhir.ehdsi.eu/ncp-api/sequence-pat.html>
- Version: 10.0.0-ci build
- sha256: `a2dbe5319d13bcfad47cc61dec2061653ddb649399e3a17deac8b22657d10eed`
- Licence: CC0-1.0: a page of the implementation guide whose ImplementationGuide resource declares license CC0-1.0
- Note: The rendered Patient Identification page of the current build; a new build fails the pin loudly.

### `ehdsi-ncp-api-index.html` (committed)

- Source: <https://build-fhir.ehdsi.eu/ncp-api/index.html>
- Version: 10.0.0-ci build
- sha256: `8b6717715676398ff1fe6af29427f5dd4e262de8341a1d5b0f8bcc775527a3b4`
- Licence: CC0-1.0: a page of the implementation guide whose ImplementationGuide resource declares license CC0-1.0
- Note: The rendered home page of the current build, with the guide scope (NCPeH to NCPeH only); a new build fails the pin loudly.

### `ehdsi-ncp-api-sequence-doc.html` (committed)

- Source: <https://build-fhir.ehdsi.eu/ncp-api/sequence-doc.html>
- Version: 10.0.0-ci build
- sha256: `2505024c3f37cccd8d3043a6629e3962d833aba2bcea621c628ca4fb35ee384a`
- Licence: CC0-1.0: a page of the implementation guide whose ImplementationGuide resource declares license CC0-1.0
- Note: The rendered Document Retrieval page of the current build, with its implementation pre-requisites; a new build fails the pin loudly.

### `openncp-v10.1.0.tar.gz` (cache only, not redistributed)

- Source: <https://code.europa.eu/ehdsi/ehealth/-/archive/v10.1.0/ehealth-v10.1.0.tar.gz>
- Version: tag v10.1.0, commit bac7cc3ef88fe5dee01287c2dfc01fc00d5c945f (2026-09-29)
- sha256: `945dcfc7da3f9aaaa4a0aa57be7ee919be0c3f33a1796fffcffcd24f04fae499`
- Licence: Apache-2.0: the LICENSE and NOTICE files in the archive
- Not redistributed: the script fetches it into `.vendor-cache/ehdsi/`, which git
  ignores; this repository carries none of its content.
- Note: Evidence of the MyHealth@EU transport stack (XCPD, XCA, XDR, SAML assertions, SMP discovery), never an oracle and never a source of code, so it is kept out of the repository by decision.
