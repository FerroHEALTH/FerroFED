<!-- SPDX-FileCopyrightText: Cadasto B.V. -->
<!-- SPDX-License-Identifier: BUSL-1.1 -->

# A national contact point

A national contact point for digital health connects a Member State's
healthcare providers to MyHealth@EU and answers the requests that
health professionals of other Member States send through it (Regulation
(EU) 2025/327 Art 23, vendored as
[`docs/specs/eu-ehds/reg-eu-2025-327-en.xhtml`](https://github.com/FerroHEALTH/FerroFED/blob/main/docs/specs/eu-ehds/reg-eu-2025-327-en.xhtml)).
The part of a contact point that reaches into its own country is its
national connector. FerroFED is one of the national infrastructures a
national connector can call: it serves the connector on the FHIR face, the
same interface every other client of the European exchange format uses.

The MyHealth@EU NCPeH API guide (9.1.0, and its current build 10.0.0-ci)
specifies only the exchange between two contact points: "It is out of scope of this guide to define the
interfaces with the National Connector and/or between the National
Connector and National Infrastructure". Implementing Regulation (EU)
2026/2083 Art 3(6) leaves "the operation of national infrastructures" with
the contact point. How a national connector reaches FerroFED is therefore
FerroFED's own design, recorded in `docs/architecture.md` (decisions A67 to
A72).

## Connecting a national connector

You connect a contact point in four steps:

1. Serve the FHIR face under `[fhir]`, with the members that serve
   prescriptions and dispensations in `[[fhir.serve]]`
   ([The patient summary over FHIR](patient-summary.md),
   [Prescriptions and dispensations over FHIR](prescriptions.md)).
2. Trust the issuer of the connector's tokens as an `[auth.issuer.<name>]` of
   `kind = "federation"` with `sender_constraint = "required"`, and give it
   an `[auth.issuer.<name>.federation]` table that sets `contact_point = true`
   ([Authentication](../operate/authentication.md)).
3. Name that issuer in a `[[federation.contact_point]]`, with the header the
   connector sends its correlation identifier in
   ([National contact points](../operate/contact-point-issuers.md#national-contact-points)).
4. Give FerroFED its own PostgreSQL store with `[store]`, which a
   contact-point issuer needs; without it the gateway refuses to start
   ([FerroFED's own store](../operate/store.md)).

```toml
[fhir]
base = "/fhir"
id_key_file = "/run/secrets/fhir-id-key"

[[fhir.serve]]
category = "Electronic-Prescriptions"
members = ["node-a", "node-b"]

[[fhir.serve]]
category = "Electronic-Dispensations"
members = ["node-a", "node-b"]

[auth.issuer.ncp]
issuer = "https://ncp.example.org"
kind = "federation"
audience = ["https://gateway.example.org/fed"]
sender_constraint = "required"

[auth.issuer.ncp.federation]
contact_point = true
mapping = "ehdsi"
countries = ["LU"]
fields."professional.country_code" = [{ constant = "LU" }]
fields."professional.issuing_authority_name" = [{ constant = "Example HP Register" }]
fields."provider.issuing_authority_name" = [{ constant = "Example HCP Register" }]

[[federation.contact_point]]
issuer = "https://ncp.example.org"
correlation_header = "ncp-correlation-id"

[store]
url_file = "/run/secrets/ferrofed/store-url"
```

Your contact point's authorization server writes what it read from the
validated HP Identity Assertion and the treatment relationship confirmation
(TRC) into the token. Each attribute IHE ITI TF-2 3.71.4.2.2.1.1 has a claim
for is that claim under `extensions.ihe_iua`: `subject_name`,
`subject_organization`, `subject_organization_id`, `subject_role`,
`purpose_of_use`, `home_community_id`, `national_provider_identifier` and
`person_id`. Every other attribute is under the `ehdsi` claim at its
`ferrohealth-smart` field name (`ehdsi.professional.hp_identifier`,
`ehdsi.point_of_care` and so on). The patient of the TRC, its `subject-id`
(eHDSI SAML Profile 10.0.0 §4.3), travels in `extensions.ihe_iua.person_id`
as one `system|value` token. The assertion carries no country and no issuing
authority, so you configure them as constants for the contact point: the
country of the contact point, and the authorities that issue its
professionals' and providers' identifiers. The connector reaches the
gateway over mutual TLS, and each token is bound to the connector's client
certificate in its `cnf` claim (RFC 8705 §3).

### The exchange your authorization server answers

No product we can name accepts the HP Identity Assertion as a token to
exchange. RFC 7522 needs a `bearer` assertion, and the identity assertion is
`sender-vouches` (eHDSI SAML Profile 10.0.0 §2.1). So your Member State runs
the authorization server acting for NCPeH-A. FerroFED publishes the
exchange it expects that server to answer, and its test suite runs a harness
that answers it the same way:

- **The request.** The national connector sends an RFC 8693 token exchange
  (§2.1): `grant_type` `urn:ietf:params:oauth:grant-type:token-exchange`,
  with the identity assertion, base64url, as `subject_token` of
  `subject_token_type` `urn:ietf:params:oauth:token-type:saml2`. Once the
  patient is identified, it adds the TRC, base64url, as `trc_token` of
  `trc_token_type` `urn:ietf:params:oauth:token-type:saml2`. A
  discovery-phase exchange sends no `trc_token`. The names `trc_token` and
  `trc_token_type` are FerroFED's own design. RFC 6749 §8.2 lets a profile
  define them, and RFC 8693 has no parameter for a second subject
  assertion.
- **The presenter.** Both assertions are `sender-vouches` and name no
  presenter (SAML Profile 10.0.0 §2.1). Your server authenticates the
  national connector of NCPeH-A before it reads either assertion, for
  instance by its client certificate (RFC 8705 §2), and refuses any other
  client `invalid_client` (RFC 6749 §5.2). NCPeH-A has verified NCP-B's
  message signature over the assertions before it hands them over
  (Messaging Profile 10.0.0 §5.5.2).
- **The checks.** Your server checks both assertions as
  `ferrohealth-smart`'s `federation::assertion::Validator::exchange` does:
  - the enveloped signature by NCP-B's trusted seal, at or above the
    Cryptographic Algorithms 9.0.0 §2 floor (an RSA key of at least 3000
    bits, SHA-256 or above, no elliptic curve);
  - the SAML Profile 10.0.0 §2 and §4 checks, with `IssueInstant`,
    `AuthnInstant` and `SessionNotOnOrAfter` held to the clock;
  - a TRC whose `Advice/AssertionIDRef` names the identity assertion's
    `@ID`;
  - each exchange admitted once while its assertions are valid (RFC 7522
    §3). The record of admitted exchanges is one store every replica of
    your server shares, keyed by a digest of the assertions' issuers and
    `@ID`s and kept until the earliest window ends, as the crate's
    `replay::ReplayGuard` describes. A replica that keeps its own record
    admits a replay another replica refused.

  It refuses an assertion or a replay with RFC 6749 §5.2 `invalid_grant`,
  naming the Requirements Catalogue 10.0.0 §1.25 code, and answers
  `server_error` when the replay record cannot be read.
- **The token.** It carries the `ehdsi` claim `Exchange::claim` writes, is
  bound to the connector's certificate, and lives no longer than
  `Exchange::ends`, the earliest end of either assertion's window and
  session.

`ferrofed config check` reads the tables, and `OPTIONS {base}/` declares the
contact point under `federation.national_contact_point`, so the connector's
operator can check what the gateway expects. You see the running values on
the operator console's Configuration page, on its Authentication tab, and in
the running configuration of the admin listener
([The running configuration](../operate/configuration-revisions.md#the-running-configuration)):
the contact point's issuer, the correlation header and the added countries,
and any secret by the file it is read from alone.

## What the connector calls

The connector uses the routes of the FHIR face, each with its token and,
when you declared one, its correlation header:

| Route | What it answers |
|---|---|
| `GET {fhir-base}/Patient?identifier=system\|value` | the patient lookup: the `Patient` the identity binding holds, or the empty `searchset` |
| `GET {fhir-base}/Patient/$summary?identifier=system\|value` | the patient summary built from every member that holds the patient |
| `GET {fhir-base}/DocumentReference?patient.identifier=system\|value` | the document list |
| `GET {fhir-base}/MedicationRequest?patient.identifier=system\|value` | the patient's prescriptions at the serving members |
| `GET {fhir-base}/MedicationRequest/{id}` | one prescription |
| `POST {fhir-base}/MedicationDispense` | a dispensation, written to the member that owns its prescription |
| `PUT {fhir-base}/MedicationDispense/{id}` | the discard of a dispensation, `status` `entered-in-error`, written to the member that holds it |

The connector names the patient by the national identifier its own
identity services confirmed, with that identifier's system. The gateway
resolves it as it resolves any subject, through the configured identity
binding, and answers a patient no member holds and a patient every member
restricts alike.

### The treatment relationship binding

The patient lookup is the identification step and needs no TRC. Every other
route reaches patient data, and the gateway holds it to the patient the
token's `extensions.ihe_iua.person_id` names (eHDSI XCA Profile 8.0.1
§4.2.1 and §4.2.2):

- A token with no `extensions.ihe_iua.person_id`, or one that is not
  `system|value`, is refused `403 forbidden` with the diagnostics
  `trc-missing`, and nothing is asked of anyone.
- The patient a summary, a document list or a prescription search names must
  be the TRC's patient, compared on the system and the value before the
  identity binding or any member is asked. A dispensation's `subject` must
  carry the TRC's identifier.
- The gateway resolves the TRC's patient at every member before the request
  goes on. A read of a prescription, a dispensation or a document by its id,
  and a withdrawal, reaches its member only when the resource sits in that
  patient's own EHR there.
- A request outside the TRC's patient, a patient no member holds, and any
  other `not-found` on these routes all get one answer: `404 not-found`,
  whose `issue.details` carries the refusal `trc-patient-mismatch`
  (`https://ferrofed.eu/fhir/CodeSystem/refusal`) and the service's
  Requirements Catalogue 10.0.0 §1.25 code
  (`https://ferrofed.eu/fhir/CodeSystem/myhealth-eu-exception`):
  `ERROR_PS_NOT_FOUND` for the summary and its documents,
  `ERROR_ORCD_NOT_FOUND` for a laboratory report, and `ERROR_EP_NOT_FOUND`
  for prescriptions and dispensations. Nothing in it tells the cases apart,
  so the connector answers "No Data" as XCA §4.2.2 asks. The legacy numeric
  codes of the NCPeH Components Specifications 10.0.0 appendix 6.4 are never
  used.
- A request outside the TRC's patient is a security event. It is logged
  under the target `ferrofed::security` as `trc-patient-mismatch` and counted
  in the security metrics. The event names the contact point, the
  professional (`hp_identifier`, its issuing authority and country) and the
  request id, and names both patients by pseudonym alone: the first 16 bytes
  of an HMAC-SHA256 under a key the process generates at start and never
  writes anywhere (eHDSI Section I Security Policies 10.0.0 SR 5). The
  contact point's own audit trail carries the patient, joined by the
  correlation identifier. Blocking the professional, which XCA §4.2.2 asks
  as a SHOULD, stays with the contact point.

### Dispensations and their discard

eHDSI SAML Profile 10.0.0 §2.5 has a professional carry at least `PPD-046`
for a notification on dispensation and on its discard. When the token's
`ehdsi.professional.permissions` lists permissions without it, the gateway
refuses the dispensation `403 forbidden` with `permission-missing` and
`ERROR_SEC_GENERIC`, and the discard with `discard-refused` and
`ERROR_ED_DISCARD_FAILED`. A token that lists no permissions is not held to
it.

A discard is admitted only within 24 hours of the dispensation and from the
point of care that dispensed it (MyHealth@EU Requirements Catalogue 10.0.0
07.04; NCPeH Components Specifications 10.0.0 §3.1.6.4.2, "issued by the
same HCPO"). The identity assertion names the point of care by a name
alone, so the gateway matches identifiers:

- When the owner creates a contact point's dispensation, the gateway keeps
  the token's `extensions.ihe_iua.subject_organization_id` (the
  assertion's `organization-id`) and the identifier of the `Organization`
  the dispensation names on `performer.actor`, contained or by its logical
  identifier (HL7 Europe MPD 1.0.0), for 24 hours in
  [FerroFED's store](../operate/store.md).
- A contact point's discard must carry the same `organization-id` and name
  the same facility on `performer.actor`. One from another organisation or
  facility, one after 24 hours, and one of a dispensation the gateway kept
  no dispenser of (written by another caller, or naming no facility) is
  refused `403 forbidden` with `discard-refused` and
  `ERROR_ED_DISCARD_FAILED`, and the member is never asked.

Other callers' discards are not held to this; the member decides.
- A TRC patient the cross-reference cannot resolve at every member, or a
  deployment with no cross-reference, is answered `424`
  `patient-context-unavailable` with nothing sent, and logged under
  `ferrofed::security` as `trc-patient-unresolved` with the cause.

No specification governs the binding across members, the code systems the
codes travel under, or the pseudonym: they are FerroFED's own design over the
XCA rule that the contact point of the country of affiliation compares the
patients. The FHIR face is the contact point's path.

### The binding on the ITS-REST face

A contact point's token is admitted to the ITS-REST face as well, and the
gateway holds a patient-data request there to the same TRC patient, in the
answers ITS-REST gives (openEHR ITS-REST 1.1.0; eHDSI XCA Profile 8.0.1
§4.2.1 and §4.2.2):

- A token with no `extensions.ihe_iua.person_id` is refused `403` with the code
  `trc-missing` on every route that reaches patient data: the query routes,
  the EHR API and the DEMOGRAPHIC API. A definition request reaches no
  patient data and needs none.
- A query, ad hoc or stored, sent by `POST` or `GET`, must name the TRC's
  patient, compared on the namespace and the value before the demographics
  supplier, a localizer, the consent pre-filter or any member is asked. A
  query scoped to one `ehr_id` (N29) must be scoped to one of that patient's
  own `ehr_id`s at the member it goes to.
- A request under `{base}/v1/ehr/{ehr_id}`, reads and writes alike, goes
  only to the member where that `ehr_id` is the TRC patient's own EHR,
  located through the TRC patient's pairs: the `ehr_id` index is not read
  and no member is probed. `GET {base}/v1/ehr` by subject must name the TRC's
  patient.
- Another patient, an EHR of another patient, a TRC patient no member holds,
  and a TRC patient every member that holds it restricts all get one answer:
  `404` with the code `subject-unavailable`, the answer an unavailable
  subject gets when consent exclusions are withheld, which a contact point's
  request always is. Nothing in it tells the cases apart, and no member is
  sent anything.
- A query that names no patient and is scoped to no `ehr_id`, the creation
  of an EHR, and a DEMOGRAPHIC request name nothing a TRC binds: each is
  refused `403` with the code `trc-unbound`, with nothing sent.
- Every request outside the TRC's patient is the same `trc-patient-mismatch`
  security event the FHIR face records, naming the professional and both
  patients by pseudonym alone.

ITS-REST has no MyHealth@EU service, so its answers carry no §1.25
`*_NOT_FOUND` code ([Error codes](errors.md#subject-unavailable)).

For every request of the contact point, the gateway:

- holds the token to the MyHealth@EU contact-point profile of
  `ferrohealth-smart` (eHDSI SAML Profile 10.0.0 §2.1, §2.3), bound to the
  connection's client certificate, and refuses one that falls short before
  any member is asked;
- withholds every consent exclusion, whatever `[federation.consent]
  disclose` says (Regulation (EU) 2025/327 Art 8, Art 11(5));
- writes one access record naming the foreign professional by their
  identifier and the provider, marked as asserted by the contact point,
  with the correlation identifier and no name or address
  ([Audit](../operate/access-log.md#a-request-a-national-contact-point-relays));
- tells each member the foreign professional and provider in the caller's
  conveyance, with no name or address (GDPR Art 5(1)(c)), and sends no
  patient identifier to any member (Federation Tier §5.4.1, N33).

The gateway never refuses a contact-point request because of the
professional's role or the point of care: it conveys both for the record and
for the member's information. The country of affiliation must not deny
access on them (MyHealth@EU Requirements Catalogue v10.0.0, 01 and 01.02),
so a member that applies its own release rule to a contact-point request
must not use them either.

## The emergency access limit

A health professional may ask for a patient's data in an emergency, when the
patient cannot confirm their will, with the purpose of use `EMERGENCY`
(eHDSI SAML Profile 10.0.0 §2.3). eHDSI Section II Security Services 10.0.0
§2.5 has the contact point of the patient's country provide such access
and limit it: "No more than five emergency access attempts per HP per
24-hour period", which each country may tighten. The NCPeH Architecture
Specifications 10.0.0 §5.1.9 make an emergency access past the
country-defined threshold a deny response. Implementing Regulation (EU)
2026/2083 Art 4(1) binds the contact points to these specifications.
FerroFED applies the limit on the national side, behind the contact point,
so the limit holds even though the contact point's own policy runs
elsewhere. Where and how the count is kept is FerroFED's own design.

A contact point's request is an emergency access when its token declares a
purpose of use that `[[access_log.emergency_purpose]]` names, the same rule
that marks the access record ([Emergency
access](../operate/access-log.md#emergency-access)). Declare the code your
contact point's tokens carry:

```toml
[[access_log.emergency_purpose]]
system = "urn:uuid:3bc18518-d305-46c2-a8d6-94bd59856e9e"   # the system your tokens name
code = "EMERGENCY"

[emergency]
threshold = 5        # 1 to 5: emergency accesses one professional is granted in one window
window = "1d"     # up to 24 hours: the window
```

| Key | Default | What it sets |
|---|---|---|
| `threshold` | `5` | how many emergency accesses one professional is granted in any window, 1 to 5 |
| `window` | `1d` | the window, at most 24 hours (`1d`) and at least one second |

The defaults are the §2.5 baseline. A country may only tighten it, so
`config check`, the start and a reload refuse a `threshold` above 5 or a
`window` above 86400, naming §2.5:

```text
emergency.threshold is 6, above the baseline of 5 emergency access attempts per health professional per 24-hour period of eHDSI Section II Security Services 10.0.0 §2.5, which a country may only tighten
```

A `threshold` or a `window` of zero is refused too: §2.5 has every country
provide emergency access, so FerroFED never refuses it by default. A reload
applies a changed limit. `OPTIONS {base}/` declares the limit in effect
under `federation.national_contact_point.emergency`, as `threshold` and
`window`, so the contact point's operator can check what the gateway
holds its professionals to.

How the gateway counts:

- **Per professional.** The professional is the one the token relays: the
  contact point, `country_code`, the issuing authority and `hp_identifier`,
  the assertion's `NameID` (Implementing Regulation (EU) 2026/2099 Annex
  Table 1; eHDSI SAML Profile 10.0.0 §2.1).
- **Every request that reaches patient data.** The summary, the document
  list, a document, a prescription search and read, and a dispensation each
  count once. The patient lookup is the identification step and is never
  counted.
- **In any window.** The window slides: any span of `window` seconds holds
  at most `threshold` granted accesses of one professional. A denied
  attempt is not counted, so the professional is granted again once the
  oldest access leaves the window.
- **Across replicas and restarts.** The count lives in FerroFED's own store
  (`ferrofed.emergency_access`, [FerroFED's own store](../operate/store.md)),
  read and incremented in one statement, so replicas share one count and a
  restart keeps it. The table names each professional by a SHA-256 digest
  alone.

Past the limit the request is denied before any member is asked. On the
FHIR face the answer is `403 forbidden`, whose `issue.details` carries the
refusal `emergency-limit-reached`
(`https://ferrofed.eu/fhir/CodeSystem/refusal`) and `ERROR_SEC_GENERIC`
(`https://ferrofed.eu/fhir/CodeSystem/myhealth-eu-exception`; eHDSI XCA
Profile 8.0.1 §2.2.3, "Security validations for the request or the
requestor failed"). Its diagnostics note that too many attempts for an
emergency access have been made, as §2.5 asks. The access record of the
denied attempt carries the emergency mark, and its outcome description
names the anomaly warning `EHDSI_WARNING_SEC_UNEXPECTED_NUMBER_OF_REQUESTS`
(NCPeH Architecture §5.1.9), so the contact point and the national audit
see it. The denial is also the security event `emergency-limit-reached`,
logged under `ferrofed::security` and counted in the security metrics,
naming the contact point and the professional.

When the store does not answer, an emergency access cannot be counted, so
it is refused `503 emergency-uncounted` and no member is asked. A request
that is no emergency access never touches the count.

The count does not depend on the access log. A development gateway with
`[audit] destination = "off"`, which keeps no access record, still counts
and denies a contact point's emergency accesses: the limit is a deny
decision (NCPeH Architecture §5.1.9), apart from the access record of
Regulation (EU) 2025/327 Annex II 3.2. Such a denial carries no access
record and is still the security event `emergency-limit-reached`. The
`[[access_log.emergency_purpose]]` entries and the store are what the count
needs either way.

## Anomaly detection

The NCPeH Architecture Specifications 10.0.0 §5.1.9 give the contact point
an anomaly detection "based on a configurable rule", with three warnings:

| Warning | Raised when |
|---|---|
| `EHDSI_WARNING_SEC_UNEXPECTED_NUMBER_OF_REQUESTS_FOR_UNIQUE_PATIENT` | too many requests for one patient in the window, counted "even in case of a request for a non existing patient" |
| `EHDSI_WARNING_SEC_UNEXPECTED_NUMBER_OF_REQUESTS_FOR_UNIQUE_POINT_OF_CARE` | too many requests from one point of care in the window |
| `EHDSI_WARNING_SEC_UNEXPECTED_NUMBER_OF_REQUESTS` | too many requests in all in the window |

A breach is persisted "as a warning" in the audit record, and "does not
block traffic". FerroFED sees every request a contact point relays with
what these rules count by, so it counts them behind the contact point, as
it does the emergency access limit. Where the counts are kept is FerroFED's
own design. The notice to the national service desk stays the contact
point's, raised from the security event and the record below.

Each rule is a table of its own, and a rule you leave out is not counted.
No rule is in effect by default:

```toml
[anomaly.patient]          # by the patient of the treatment relationship confirmation
threshold = 20
window = "1h"

[anomaly.point_of_care]    # by the identity assertion's point of care
threshold = 200
window = "1h"

[anomaly.requests]         # every request of every contact point
threshold = 5000
window = "1h"
```

| Key | What it sets |
|---|---|
| `threshold` | how many requests one window holds; each request past it raises the rule's warning, at least 1 |
| `window` | the window, at least one second; it opens at the first request counted in it |

A `threshold` or a `window` of zero is refused, naming the key. A reload
applies changed rules. `OPTIONS {base}/` declares the rules in effect
under `federation.national_contact_point.anomaly`, beside the emergency
limit, each as `threshold` and `window_s`, or `null` when left out.

How the gateway counts:

- **Every request that reaches patient data**, the patient lookup
  included, since §5.1.9 counts a request for a patient who does not exist.
  A request with no treatment relationship confirmation is not counted by
  patient, and one whose assertion names no point of care is not counted by
  point of care.
- **In fixed windows.** A window opens at the first request it counts and
  ends `window` later; the next request after that opens a new one.
- **Across replicas and restarts**, in FerroFED's own store
  (`ferrofed.contact_point_requests`), one statement per request for every
  rule. The table names each patient and point of care by a SHA-256
  digest alone.
- **Whether or not an access log is kept.**

A request past a rule's threshold is served. It is the security event
`unexpected-number-of-requests` under `ferrofed::security`, one line per
warning, naming the warning, the contact point and the patient by its
pseudonym alone; with an access log, its record's outcome description
carries each warning, separated by `; `, after any description the record
already had. When the store does not answer, the request is served
uncounted and is the security event `anomaly-uncounted`.

## Failures the connector relays

The contact points exchange a common set of exceptions, and the national
answer travels with the one the contact point sends on (Requirements
Catalogue v10.0.0, §1.25). Every failure of the face is an
`OperationOutcome` whose status and issue type tell the connector which kind
it is:

| What happened | Status and issue type | Temporary? |
|---|---|---|
| A member, the identity binding, the access record or the store that counts emergency accesses could not answer in time or at all | `503` `transient`, `504` `timeout` | yes, the connector may ask again |
| A member answered with an error, named in the outcome | `424` `incomplete` | the member's, which the outcome names |
| The owner of a prescription failed on a dispensation or could not be reached | `502` `exception`, the member's own issues after the gateway's when it sent some | unknown: read the prescription before sending again |
| The request is malformed or misses a parameter | `400` `invalid` | no |
| The token falls short of the MyHealth@EU contact-point profile | `403` `forbidden` | no, until the contact point sends what the assertion carries |
| The token names no TRC patient | `403` `forbidden`, `trc-missing` | no, until the contact point sends it |
| The professional reached the emergency access limit | `403` `forbidden`, `emergency-limit-reached` and `ERROR_SEC_GENERIC` | yes, once the oldest emergency access leaves the window |
| No member holds the patient, or the prescription, or the request is outside the TRC's patient | `404` `not-found`, `trc-patient-mismatch` and the service's `*_NOT_FOUND` code | no |
| The member that owns the prescription refused the dispensation | `409` `conflict`, the member's own issues after the gateway's | no |
| The gateway failed on its own | `500` `exception` | no |

A patient no member holds and a patient every member restricts answer
alike, so the connector reports both as a patient with no data.

### The §1.25 code of every refusal

Every refusal to a contact point names its Requirements Catalogue 10.0.0
§1.25 exception code, so the national connector maps it to the code NCPeH-A
answers its NCP with. An ITS-REST error body carries it in `ncp_error`, a
FHIR `OperationOutcome` in its `issue.details`
(`https://ferrofed.eu/fhir/CodeSystem/myhealth-eu-exception`), and the
access record leads its outcome description with it. No legacy numeric code
of the NCPeH Components Specifications 10.0.0 appendix 6.4 is ever issued.

| Refusal | §1.25 code |
|---|---|
| A token the contact-point profile refuses | the code `ferrohealth-smart` gives it: `ERROR_HPI_NO_INFORMATION`, `ERROR_HPI_INSUFFICIENT_INFORMATION`, `ERROR_HPI_HAI_NO_INFORMATION`, `ERROR_HPI_POC_NO_INFORMATION`, `ERROR_HPI_AUTHENTICATION_NOT_RECEIVED` or `ERROR_SEC_DATA_INTEGRITY_NOT_ENSURED` |
| Any other refused token, its key set unreadable included | `ERROR_SEC_GENERIC`, as `ferrohealth-smart` gives it |
| A patient-data request whose token names no TRC patient (`trc-missing`) | `ERROR_SEC_DATA_INTEGRITY_NOT_ENSURED` (requirement 11.01.02), the code `ferrohealth-smart` gives every other missing assertion attribute |
| A scope, operation or rights refusal, a request a TRC binds nothing to, and the emergency access limit | `ERROR_SEC_GENERIC` |
| A member, the identity binding or a service it needs cannot answer | `ERROR_REGISTRY_NOT_AVAILABLE` |
| Outside the TRC's patient, or a patient no member holds | the service's `*_NOT_FOUND` |
| The gateway's own defect, or its own record that failed | `ERROR_INTERNAL_ERROR` |

The gateway holds no table of its own for a refused token: the code is the
one the shared crate's refusal carries. Which code each of the gateway's own
refusals takes is FerroFED's own design over the catalogue's rows. A
restricted patient answers a contact point exactly as a patient no member
holds, code included (Regulation (EU) 2025/327 Art 8), so a contact point
never reads `ERROR_NO_CONSENT`.

The end-to-end test `e2e::national` drives these routes from the harness
national connector of `tools/ferrofed-testkit` over two FerroEHR nodes.

## What stays with the contact point

FerroFED answers the national connector in the exchange format of the FHIR
face, and does nothing on the contact point's side of the connector. These
stay with the contact point:

- **Patient identification.** The contact point identifies the patient
  against its Member State's identity services. FerroFED relays a
  demographic identification, or one by the attributes of an EU digital
  identity wallet, to those services with `POST {fhir-base}/Patient/$match`
  and answers one person or none, never a choice among several
  ([Identifying a patient by demographics](patient-summary.md#identifying-a-patient-by-demographics)).
  The connector may look a confirmed identifier up with
  `GET {fhir-base}/Patient?identifier=`, the patient lookup Xt-EHR D5.1
  §3.4.6 asks of every producer EHR system and has a consumer use
  ([Looking a patient up](patient-summary.md#looking-a-patient-up)), and
  `metadata` names the identifier systems and attributes the gateway
  identifies a patient by, for the contact point's national configuration.
- **The eHDSI CDA and the PDF of the original.** FerroFED emits no eHDSI
  CDA pivot document, no national CDA and no PDF. The contact point of the
  country of affiliation passes on a PDF of the original summary in its
  language (Requirements Catalogue v10.0.0, 05.02); every section of the
  gateway's document carries that original information as its generated
  narrative, from which the contact point renders it. Regulation (EU) 2025/327 recital 26 allows different
  profiles at the level of EHR systems and of contact points, and the
  transformation to the contact point's profile is the contact point's.
  MyHealth@EU runs its Patient Summary and ePrescription services on CDA,
  and its FHIR guides for them are proofs of concept; the reference
  contact point, OpenNCP, validates and transcodes the CDA in its own
  Transformation Manager.
- **The original clinical documents.** A laboratory, discharge or imaging
  document or an image a member serves itself passes through the gateway
  byte for byte, with the media type the member sent
  ([A member's own laboratory reports](laboratory-reports.md#a-members-own-laboratory-reports)).
  The gateway lists it only when its `DocumentReference` carries the header
  data of MyHealth@EU `DocumentReference-minimal-myhealtheu` and a media
  type, and serves the bytes only as a PDF/A-1, JPEG or PNG, or DICOM for
  imaging, that matches that media type (Requirements Catalogue v10.0.0,
  08 and 08.01). Wrapping it for the cross-border exchange is the contact
  point's. A report
  the gateway writes from an openEHR composition is a new document in the
  exchange format, and no original.
- **Translation into other languages, and transcoding by default.**
  Implementing Regulation (EU) 2026/2083 Art 3(4) and (5) give the mapping
  and translation of codes to the Member State, with the Commission's
  central terminology service, and the national infrastructure is part of
  the Member State. With `[eehrxf.terminology] transcode = "myhealth-eu"`
  a deployment that is the contact point's national infrastructure
  transcodes on the national side through its terminology server: the
  summary and the reports gain the codings the MyHealth@EU bindings take
  ([Transcoding for MyHealth@EU](terminology.md#transcoding-for-myhealtheu)),
  and a received dispensation is translated back into its owner's code
  systems
  ([Translating a dispensation](prescription-members.md#translating-a-dispensation-into-the-members-code-systems)).
  Without that option, transcoding stays with the contact point.
- **HCP and treatment-relationship assertions, SMP and cross-border
  transport.** They belong to the exchange between contact points, which
  the NCPeH API guide specifies, and to the secure network the contact
  points use (2026/2083 recital 6). FerroFED builds no XCPD, XCA or XDR
  responder and reads no SAML assertion.
- **The exchange log.** 2026/2083 Art 15(1)(f)(ii) puts the log of the
  cross-border exchange on the contact point. FerroFED keeps its own access
  record, which the correlation identifier joins to that log.
- **The joint-controller role.** Regulation (EU) 2025/327 Art 23 makes the
  contact points joint controllers for the processing in MyHealth@EU
  (2026/2083 recital 19).

## The sources these decisions were checked against

The Commission has not adopted the implementing act on the exchange
format (Regulation (EU) 2025/327 Art 15(1)). It published the draft act for
feedback on 2026-11-23 (Have your say initiative 17512, Ares(2026)10884928,
`scripts/vendor/ehds-drafts.sh`). The draft fixes HL7 FHIR R4 and the HL7
FHIR REST API for every priority category at the level of EHR systems (its
Art 3 and Annex II) and says nothing of the contact point's side, so the
list above stands. The Xt-EHR joint action's deliverables D6.1 (Patient
Summary) and D6.2 (electronic prescription and dispensation), the work the
draft builds on (`scripts/vendor/xt-ehr.sh`), describe the flow. Their
cross-border flow agrees with the list above: the contact point of the
patient's country retrieves the summary from the national systems, the
patient's identity is confirmed before the request, and transformation and
translation happen at the contact point (D6.1 §8.2.1). D6.2 §6.2 says the
existing CDA services move to FHIR over time. D5.1 has the contact point
query the producer EHR systems through the interoperability component as
a consumer (§7.1.1), and asks each producer for a patient lookup, a
document list and a summary retrieval (§3.4.6, §3.5.4, §6.6). FerroFED
caches every published Xt-EHR deliverable.

The decisions were also checked against the public MyHealth@EU material,
vendored by `scripts/vendor/myhealth-eu.sh` and `scripts/vendor/eu.sh`:
the MyHealth@EU FHIR guides (core, Patient Summary, ePrescription and
eDispensation, laboratory, discharge and imaging reports, vaccination and
the NCPeH API), the eHDSI CDA reference test documents, and the OpenNCP
Transformation Manager's Schematrons and coded element list.

The decisions were checked again on 2026-10-29 against the MyHealth@EU
Requirements Catalogue v10.0.0 (W10-Operation Ready, 2026-03-06), cited by
requirement id only: rows 01 to 05, 10, 11 and 12, the summary use case
(§1.1) and the exception handling (§1.25), and on 2026-11-10 row 08. They
hold, with two amendments of FerroFED's own: the gateway never refuses on
the professional's role or point of care, and the PDF of the original is
the contact point's, rendered from the narrative. The catalogue is
privileged-access and FerroFED has no grant to reuse it (Commission
Decision 2011/833/EU Art 2(2)(c)), so this page and `docs/architecture.md`
cite it by version, section and requirement id only and carry none of its
text. This is FerroFED's own reading, not a MyHealth@EU compliance check.
The result for every requirement id, with its status and evidence, is on
[MyHealth@EU self-assessment](../evaluate/myhealth-eu.md). When the Art 15(1)
act is adopted, the decisions behind this page are checked again.
