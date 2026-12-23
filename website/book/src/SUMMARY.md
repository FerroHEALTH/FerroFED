<!-- SPDX-FileCopyrightText: Cadasto B.V. -->
<!-- SPDX-License-Identifier: BUSL-1.1 -->

# Summary

[Introduction](introduction.md)

# Tutorials

- [Your first federated query](tutorials/first-federated-query.md)

# How-to guides: integrate

- [The client contract](integrate/client-contract.md)
  - [Follow-ups](integrate/follow-ups.md)
  - [Templates, definitions and demographics](integrate/templates-and-demographics.md)
  - [Stored queries](integrate/stored-queries.md)
- [The patient summary over FHIR](integrate/patient-summary.md)
  - [The document list over FHIR](integrate/document-list.md)
  - [Receiving a document over FHIR](integrate/receiving-a-document.md)
  - [Laboratory reports over FHIR](integrate/laboratory-reports.md)
  - [Discharge reports over FHIR](integrate/discharge-reports.md)
  - [Imaging reports over FHIR](integrate/imaging-reports.md)
  - [The vaccination history over FHIR](integrate/vaccination-history.md)
  - [Terminology on the FHIR face](integrate/terminology.md)
- [Prescriptions and dispensations over FHIR](integrate/prescriptions.md)
- [Prescription members and the map mode](integrate/prescription-members.md)
- [A national contact point](integrate/national-contact-point.md)

# How-to guides: deploy and operate

- [Instructions for use](operate/instructions-for-use.md)
- [A production deployment](operate/production.md)
  - [Preparing each CDR](operate/preparing-a-cdr.md)
- [What FerroFED runs beside](operate/deployment-shape.md)
- [The container image and the quickstart](operate/container.md)
- [Serve it over HTTPS](operate/https.md)
  - [The Kubernetes package](operate/kubernetes.md)
- [Upgrading](operate/upgrading.md)
  - [Rollback](operate/rollback.md)
- [Decommissioning](operate/decommissioning.md)
- [Configuration](operate/configuration.md)
  - [Service endpoints and their TLS](operate/service-endpoints.md)
  - [TLS on the listeners](operate/listener-tls.md)
  - [The public address](operate/public-address.md)
  - [The registry](operate/registry.md)
    - [The registry in FHIR form](operate/registry-fhir.md)
  - [Identity resolution](operate/identity.md)
  - [Localization](operate/localization.md)
  - [Consent](operate/consent.md)
    - [Withholding consent exclusions](operate/consent-exclusions.md)
  - [The audit trail](operate/audit.md)
    - [The access log](operate/access-log.md)
    - [Labelling the access records](operate/access-labels.md)
  - [Client authentication](operate/authentication.md)
    - [National contact point issuers](operate/contact-point-issuers.md)
    - [Behind FerroSMART](operate/behind-ferrosmart.md)
  - [Patient grants](operate/patient-grants.md)
  - [Onward credentials](operate/onward-credentials.md)
    - [Onward credentials of the Dutch binding](operate/onward-credentials-nl.md)
  - [Queries and API areas](operate/queries-and-areas.md)
  - [Configuration revisions](operate/configuration-revisions.md)
  - [FerroFED's own store](operate/store.md)
- [Admitting a node](operate/admission.md)
- [Exporting the identity state](operate/identity-state-export.md)
- [Scoring a deployment](operate/conformance-run.md)
- [Health probes](operate/health.md)
- [Overload protection](operate/overload.md)
- [Tracing](operate/tracing.md)
- [The usage report](operate/usage-report.md)
- [The operator console](operate/operator-console.md)
- [Hardening](operate/hardening.md)
- [Troubleshooting](operate/troubleshooting.md)

# Reference

- [Command-line reference](reference/cli.md)
- [Configuration reference](reference/configuration.md)
- [Errors and status codes](integrate/errors.md)
- [Metrics](operate/metrics.md)
- [What the gateway sends a node](operate/node-requests.md)
- [What a node is told about the caller](operate/caller-token.md)
- [Conformance matrix](evaluate/conformance.md)
  - [Conformance tests](evaluate/conformance-tests.md)
- [Obligations checklist](evaluate/obligations.md)
- [Pinned versions](evaluate/versions.md)
- [Releases](operate/releases.md)
- [Licensing](evaluate/licensing.md)

# Explanation

- [How FerroFED federates](explanation/how-ferrofed-federates.md)
- [The Federation Tier with AQL](evaluate/the-federation-tier.md)
- [How it works, in diagrams](how-it-works/overview.md)
  - [A federated query, end to end](how-it-works/federated-query.md)
  - [Where the patient identifier stops](how-it-works/identifier-hygiene.md)
  - [Follow-ups and writes](how-it-works/follow-ups-and-writes.md)
  - [Definitions and stored queries](how-it-works/definitions.md)
  - [Trust and keys](how-it-works/trust-and-keys.md)
  - [Deployment](how-it-works/deployment.md)

# Compliance

- [What FerroFED claims](evaluate/what-ferrofed-claims.md)
  - [Claims review](evaluate/claims-review.md)
    - [Findings, 2026](evaluate/claims-review-2026.md)
    - [Findings, December 2026](evaluate/claims-review-2026-12.md)
- [Conformance statement](evaluate/conformance-statement.md)
- [Regulatory status](evaluate/regulatory-status.md)
  - [Category crosswalks](evaluate/category-crosswalks.md)
  - [MyHealth@EU self-assessment](evaluate/myhealth-eu.md)
  - [Information sheet](evaluate/information-sheet.md)
  - [CRA information to the user](evaluate/cra-user-information.md)
  - [Technical documentation](evaluate/technical-documentation.md)
    - [Conformity record](evaluate/conformity-record.md)
    - [Annex II checklist](evaluate/annex-ii.md)
    - [Rights of natural persons](evaluate/natural-person-rights.md)
    - [Cybersecurity risk assessment](evaluate/cra-risk-assessment.md)
  - [Receiving a document](evaluate/receiving-documents.md)
  - [Clinical safety risk file](evaluate/clinical-safety.md)
  - [Complaints and incidents](evaluate/post-market.md)
- [The §13.4 deployment decisions](operate/deployment-decisions.md)
- [Data protection](evaluate/data-protection.md)
- [Threat model](evaluate/threat-model.md)

# Contribute

- [How the work is organised](contribute/how-the-work-is-organised.md)
- [Checks and gates](contribute/checks-and-gates.md)
- [The performance gate](contribute/performance-gate.md)
- [Adding a country](contribute/adding-a-country.md)

---

[Changelog](changelog.md)
