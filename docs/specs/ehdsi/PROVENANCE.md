<!-- This file describes vendored third-party material; the bytes beside it
     keep their upstream licence, not the licence of this repository. -->

# Provenance: the MyHealth@EU NCPeH API implementation guide and OpenNCP

Vendored by `scripts/vendor/eu.sh`, each artefact pinned by its
URL and the sha256 of its bytes. Never edit a file here: change the pins in
the script and the pin-set digest in docs/VERSIONS.md, and re-run the script.

- Pin-set digest (sha256 over the sorted `mode  file  url  sha256` lines of
  the pins): `ae4c661397f8210cc402ea4bf650c60c90da21ae516398611c5776ef7e619922`
- Fetched: 2026-12-18, with the User-Agent `ferrofed-vendor (scripts/vendor)`
- Artefacts: 4 committed, 2 cache only, 0 needing
  manual retrieval
- Files in this directory: 4 besides this one, each verbatim as the
  publisher serves it
- Tree digest (sha256 over the sorted per-file `sha256  path` listing,
  `PROVENANCE.md` excluded): `7dc8d6b4b73fec94d5ba2f696b0a4ae7052ac06f062a33501e068c4c0f1fe879`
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

- Source: <https://code.europa.eu/api/v4/projects/1194/jobs/3518411/artifacts/output/package.tgz>
- Version: 10.0.0-ci (ci-build, draft, 2026-12-17, main at da4f01f4)
- sha256: `8d7067b617635939b447f8e47517f234d1d399849395fb6d56cfc696d0a35914`
- Licence: CC0-1.0: the license of the package manifest and of the ImplementationGuide resource
- Note: Not on packages.fhir.org. Pinned at the run-publisher job 3518411 of the main pipeline 751765 (commit da4f01f480, package date 20261217112247), whose artifact GitLab keeps until 2027-01-16: https://build-fhir.ehdsi.eu/ncp-api/package.tgz serves whichever of main and releases/W9 built last, so it cannot name the main build. https://fhir.ehdsi.eu/ncp-api/package.tgz still serves 9.1.0 of 2026-05-05 (sha256 a9284da494a0402758d912791cac8aa17270bfb27983e9e21e1be23b061817ad, read 2026-10-24); 9.1.1-ci added the study and image retrieval and the vaccination history; 10.0.0-ci moves the imaging body site and modality to IHE MADO 1.0.0, adds the Bundle, Immunization and MedicationRequest searches and, in the build of 2026-12-17, the doc-status search, the DocumentReference obligations on category, docStatus and content.format, and the IHE MHD 4.2.5 homeCommunityId extension. Source: https://code.europa.eu/ehdsi/hl7-fhir-ig/ncp-api.

### `fhir-ehdsi-index.html` (cache only, not redistributed)

- Source: <https://fhir.ehdsi.eu/>
- Version: as served on 2026-10-04
- sha256: `bc56387f605073238333db88a455d6db028d6bc36cba2625e83e1ae001cb2f0d`
- Licence: No licence statement on the page
- Not redistributed: the script fetches it into `.vendor-cache/ehdsi/`, which git
  ignores; this repository carries none of its content.
- Note: The index of the MyHealth@EU FHIR implementation guides; a live page. Each guide it lists is vendored by scripts/vendor/myhealth-eu.sh or scripts/vendor/eehrxf.sh.

### `ehdsi-ncp-api-sequence-pat.html` (committed)

- Source: <https://code.europa.eu/api/v4/projects/1194/jobs/3518411/artifacts/output/sequence-pat.html>
- Version: 10.0.0-ci build of 2026-12-17
- sha256: `a96288447db24aed4581d8009cce2d61f54376ac51d2b0b735cfa576063f0de2`
- Licence: CC0-1.0: a page of the implementation guide whose ImplementationGuide resource declares license CC0-1.0
- Note: The rendered Patient Identification page of the main build the package is pinned at.

### `ehdsi-ncp-api-index.html` (committed)

- Source: <https://code.europa.eu/api/v4/projects/1194/jobs/3518411/artifacts/output/index.html>
- Version: 10.0.0-ci build of 2026-12-17
- sha256: `ab1aea1b7f1fc66f7410e334ce4f33b9cef4a021a2aee0e1c4ef38de569e1531`
- Licence: CC0-1.0: a page of the implementation guide whose ImplementationGuide resource declares license CC0-1.0
- Note: The rendered home page of the main build the package is pinned at, with the guide scope (NCPeH to NCPeH only).

### `ehdsi-ncp-api-sequence-doc.html` (committed)

- Source: <https://code.europa.eu/api/v4/projects/1194/jobs/3518411/artifacts/output/sequence-doc.html>
- Version: 10.0.0-ci build of 2026-12-17
- sha256: `603f9f7933d181f1c480b801162da1c1b92cd8a75fe23fd4e8667a0e6a462c0a`
- Licence: CC0-1.0: a page of the implementation guide whose ImplementationGuide resource declares license CC0-1.0
- Note: The rendered Document Retrieval page of the main build the package is pinned at, with its implementation pre-requisites and its search table.

### `openncp-v10.1.0.tar.gz` (cache only, not redistributed)

- Source: <https://code.europa.eu/ehdsi/ehealth/-/archive/v10.1.0/ehealth-v10.1.0.tar.gz>
- Version: tag v10.1.0, commit bac7cc3ef88fe5dee01287c2dfc01fc00d5c945f (2026-09-29)
- sha256: `945dcfc7da3f9aaaa4a0aa57be7ee919be0c3f33a1796fffcffcd24f04fae499`
- Licence: Apache-2.0: the LICENSE and NOTICE files in the archive
- Not redistributed: the script fetches it into `.vendor-cache/ehdsi/`, which git
  ignores; this repository carries none of its content.
- Note: Evidence of the MyHealth@EU transport stack (XCPD, XCA, XDR, SAML assertions, SMP discovery), never an oracle and never a source of code, so it is kept out of the repository by decision.
