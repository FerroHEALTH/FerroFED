<!-- SPDX-FileCopyrightText: Cadasto B.V. -->
<!-- SPDX-License-Identifier: BUSL-1.1 -->

# Consent

A node checks consent itself, and a deployment may add a pre-filter that
drops members before dispatch. This page covers both, and the Dutch
pre-filter, Mitz.

Each node checks consent before it releases data, whatever the gateway did
first (N26, N27). The gateway never decides on release itself, and a node it
dispatches to is not thereby cleared: a localization or consent service that
named the node only means nothing upstream ruled it out (§14.3).

**A node's own refusal.** ITS-REST defines no consent signal, so the gateway
does not infer one from a status code. A node's answer is reported
`consent-denied` only when it is a `403` whose ITS-REST `Error` body carries a
`code` that the registry lists for that endpoint in `consent_refusal_codes`
([The registry](registry.md#the-registry-document)). Every other refusal is
`node-error`. The list is empty by default, so until you name the codes a
node uses, its consent refusal fails the query `424` as any node error does.
This key is FerroFED's own design, because no specification defines the
signal. A refusing node contributes no rows, never fails the query in either
completeness mode, clears `meta.federation.complete`, and its record carries
the `latency_ms` of the request it refused (§11.3, N40).

**The optional Step-1 pre-filter.** A deployment with a consent service may
drop members before dispatch (N27a). The pre-filter runs after localization
and before resolution. Each member it denies is reported `consent-denied` with
no `latency_ms`, is never resolved and never sent a request, and any `ehr_id`
the client session cached for it is dropped. A member it does not deny is
asked, and its node decides. When the consent service cannot answer, Step 1
carries no consent signal, which is the state of a deployment with no consent
service at all, so every candidate is asked and each node checks consent
itself (§13.2.1, N27a). This `pass-to-node` policy is FerroFED's own design.
The outage is never silent: the answer to a query carries it as
`meta.federation.consent.error`, mirroring `localization.error` of §14.1
([The client contract](../integrate/client-contract.md)), the pre-filter's
state on `GET {base}/operator/dependencies` turns `down` or `failing`
([Health probes](health.md)), and each call is counted in
`ferrofed_consent_prefilter_requests_total` ([Metrics](metrics.md)). A call
the pre-filter could not put to its service at all, for the patient's
namespace or for missing caller claims, is counted as `not-asked` with that
reason and leaves the health state as it was, since the service saw
nothing. The client's answer is the one a pre-filter that found nothing
gives. The pre-filter applies to every patient route: a federated query and the read
of an EHR by subject
([Follow-ups](../integrate/follow-ups.md#reading-an-ehr-by-subject)).
`OPTIONS {base}/` declares a configured pre-filter under `federation.consent`,
with its mode, that policy and `disclose`; a deployment with no pre-filter
declares nothing there. A deployment under Regulation (EU) 2025/327 Art 8
sets `[federation.consent] disclose = false`, so an answer never shows an
exclusion ([Withholding consent exclusions](consent-exclusions.md)).

**An emergency request.** A caller asserts an emergency access through the
purpose of use of its verified token, matched against
`[[access_log.emergency_purpose]]`
([Emergency access](access-log.md#emergency-access)). Whether the pre-filter's
exclusion applies to such a request is your choice, under
`[federation.consent] emergency`:

```toml
[federation.consent]
emergency = "apply"            # or "pass-to-node"
```

- `"apply"`, the default: the pre-filter applies to every request, an
  emergency one included. A member it denies is not asked.
- `"pass-to-node"`: for a request whose token declares an emergency
  purpose, the pre-filter is still asked, and every member it denies is
  asked all the same. Its node decides on its own consent, restrictions
  and the purpose the request conveys (N26, N27). The access record names
  each such member in its `ehds-emergency-access` entity
  ([Emergency access](access-log.md#emergency-access)), whatever the node
  answered; a request whose record cannot be stored is refused `503
  access-unrecorded`. The answer, the status and the log line say nothing
  of it (Art 8). The setting-aside holds for that one request: the gateway
  learns no resolution binding and no `ehr_id` route from it, so the next
  request is filtered again. A request without an emergency purpose is
  filtered as before.

The gateway never decides on its own that an emergency justifies setting a
consent decision aside. Regulation (EU) 2025/327 leaves whether the vital
interests of the data subject override a restriction or an opt-out to the
Member State (Art 8, Art 10(2), Art 11(5)), and release is the node's
decision (N26, N27). The pre-filter is optional (N27a), so whether it
applies to an emergency request is a deployment setting, and the default
keeps it for every purpose. `"pass-to-node"` needs at least one
`[[access_log.emergency_purpose]]`, or the configuration is refused.
`OPTIONS {base}/` declares the setting as `federation.consent.emergency`.

**The record of decisions.** Each replica keeps the pre-filter's decisions of
the last 24 hours, at most 10,000, and the operator surface lists them on
`GET {base}/operator/consent`, newest first, behind the operator scope, with
`outcome`, `search` (a query id) and `client` filters. `summary.clients`
counts the kept records of each client. Every time the
pre-filter is asked counts as a decision. A decision that denied a member
adds a record with one of three outcomes: `refused` when it denied every
candidate, so no member was asked; `excluded` when it denied some; and
`emergency` when an emergency purpose set its denials aside. A record names
the gateway's request id, which the query record on
`GET {base}/operator/queries` shares, the caller's client and purposes of
use, and the members by node id. It holds no patient identifier and no
reason, since the pre-filter answers allow or deny and says no more. The
specification never fails a query for consent (N6), so these outcomes are
FerroFED's own design.

In the Netherlands the pre-filter is Mitz, below. FerroFED holds no consent
table of its own, so without `[nl_gf.mitz]` no pre-filter runs and release
stays each node's decision.

## Dutch consent: `[nl_gf.mitz]`

Mitz keeps the consent Dutch patients record and answers one closed
question about it, the *gesloten autorisatievraag* (Annex B §B.6): may this
data holder make this patient's data of these categories available to this
data user, for this purpose? The gateway asks it once per data holder among
the candidates, after localization and before resolution. A member whose
holder Mitz denies for every category asked is `consent-denied` and never
asked. Every other member is asked, and its node checks consent itself:
Mitz is a filter in front of the gate, not the gate (§14.3, N27).

The wire is the VZVZ *Implementatiehandleiding Open en gesloten
autorisatievraag* 3.8.2: a SOAP 1.2 request carrying one XACML 3.0
`XACMLAuthzDecisionQuery`, over mutual TLS, with an `X-Request-Id` on every
request. VZVZ states no licence for the document, so the repository pins it
by sha256 and does not ship it; `scripts/vendor/mitz.sh` fetches it for
reading.

```toml
profile = "production"

[nl_gf.mitz]
namespaces = ["urn:oid:2.999.1"]  # client namespaces that stand for the BSN
purpose = "TREAT"                 # TREAT or COC
data_categories = ["GGC002"]      # the Mitz data categories asked about

[nl_gf.mitz.endpoint]
url = "https://mitz.example.org/geslotenautorisatievraag"
timeout = "1s"                    # one round of questions, the default, within the query's budget
tls = { client_identity_file = "/run/secrets/mitz-client.pem", trust_roots_file = "/etc/ferrofed/mitz-roots.pem" }  # mutual TLS; the roots are optional
credentials = { user = "ferrofed", password_file = "/run/secrets/mitz-password" }  # optional

[nl_gf.mitz.holders]              # each member's care provider
"node-a" = { type = "V6" }        # the URA from [nl_gf.nvi.custodians] or the directory
"node-b" = { type = "V6", ura = "ura-test-0002" }

[auth.issuer.domestic]            # the issuer of your callers' tokens
issuer = "https://issuer.example.org"
kind = "federation"
audience = ["https://gateway.example.org/fed"]

[auth.issuer.domestic.federation] # what that issuer asserts
contact_point = false
mapping = "iua"
countries = ["NL"]
issuing_authorities = ["CIBG"]
provider_identifier_prefixes = ["urn:oid:2.16.528.1.1007.3.3."]

[auth.issuer.domestic.federation.fields]  # the claims of its tokens that name the requester
"professional.country_code" = [{ constant = "NL" }]
"professional.issuing_authority_name" = [{ constant = "CIBG" }]
"professional.hp_identifier" = [{ claim = "uzi_number" }]                   # the UZI number
"professional.hp_professional_role" = [{ claim = "uzi_role" }]              # the UZI role code
"provider.healthcare_provider_identifier" = [{ claim = "ura" }]             # the URA
"provider.facility_type" = [{ claim = "organisation_type" }]
```

`endpoint.timeout` bounds one round of questions, and it is a part of
`federation.overall_timeout`: with `pdqm.endpoint.timeout` and the localizer's
budget it must end before the overall budget, or the configuration is
refused, naming the keys (§11.5). `OPTIONS {base}/` declares it as
`timeout.consent_ms`.

What a deployment must provide:

- **The BSN.** Mitz is asked by BSN. A client names the patient in a BSN
  system (`http://fhir.nl/fhir/NamingSystem/bsn`, or the BSN's OID as
  `urn:oid:2.16.840.1.113883.2.4.6.3` or dotted) or in one `namespaces`
  lists. A patient named by the pseudonymised BSN, as the NVI requires,
  cannot be asked about: the pre-filter then carries no consent signal and
  every candidate is asked, and the call is counted as `not-asked` with the
  reason `namespace` ([Metrics](metrics.md)). The pseudonym's system is never accepted in
  `namespaces`. The BSN reaches Mitz and nothing else: never a node, a log
  line or an error.
- **A holder per member.** Every registry member needs a `type`, and one
  URA from its `ura`, `[nl_gf.nvi.custodians]` or a directory that
  publishes URAs; where more than one gives it they must agree. A member
  with no holder, a holder with no URA, or a holder naming no member
  refuses the configuration.
- **The requester, in the caller's token.** The question names the
  professional who asks, by UZI number and role, and their organisation, by
  URA and type. That is always the verified caller: Mitz records the
  professional and decides on their role, so the gateway never asks for
  anyone else. The caller is a professional of another domestic party, read
  by `ferrohealth-smart` under the `federation` issuer's
  `[auth.issuer.<name>.federation]` table, whose `professional.hp_identifier`,
  `professional.hp_professional_role`, `provider.healthcare_provider_identifier`
  and `provider.facility_type` fields name the four
  ([Client authentication](authentication.md#configuration)). The `iua`
  mapping reads the first three from the IUA claims; a field the table
  configures replaces the mapping's source for it, and the professional's
  identifier and role are then required of every token of the issuer. A
  value stated without a code system is taken as written; a value that names
  one must name the question's: the URA register
  (`urn:oid:2.16.528.1.1007.3.3`), the UZI register
  (`urn:oid:2.16.528.1.1007.3.1`), the UZI role codes
  (`urn:oid:2.16.840.1.113883.2.4.15.111`) and the care provider categories
  (`urn:oid:2.16.840.1.113883.2.4.15.1060`), as the Implementatiehandleiding
  §4 names them. A caller of a SMART issuer names no requester. A caller whose token does not carry all four is
  not asked about: Mitz is not called, no member is filtered, and each node
  checks consent itself (N27). The call is counted as `not-asked` with the
  reason `caller-claims`. A token that carries them in a form the question
  does not take, such as a UZI number that is not alphanumeric or a value
  in another code system, is treated
  the same way, with the reason `caller-claims-invalid`, and so is a patient
  value the question does not take as a BSN, with `patient-value`. Neither
  is reported as a Mitz outage, since Mitz is never called, and no claim
  value appears in a label, a log line or an error.
- **TLS.** `[nl_gf.mitz.endpoint]` is Mitz's
  [endpoint table](service-endpoints.md#the-endpoint-table-of-a-service). Its
  `url` must be `https` outside `profile = "development"`.
  `credentials` takes basic credentials or the OAuth 2.0 client
  credentials grant of `[nl_gf.mitz.endpoint.credentials.oauth]` (RFC 6749 §4.4),
  never a `nuts` grant. The gateway obtains the token
  at the token endpoint, which must be `https` outside
  `profile = "development"`, caches it while it is fresh, and sends it with
  each question as a bearer token (RFC 6750 §2.1). A question Mitz answers
  `401` is asked once more with a fresh token, within the same budget.
  Whether a gateway may ask Mitz at all is a matter of admission
  to the Mitz afsprakenstelsel.

The question carries the purpose `purpose` configures, `TREAT` or `COC`,
the only values Mitz 3.8.2 admits (§3.2.4.2), never the caller's purpose
of use. Mitz has no emergency consultation situation, and the Wabvpz has
no emergency exception to its Art 15a, so `config check` notes
`emergency = "pass-to-node"` beside `[nl_gf.mitz]`: a member Mitz denies is
then asked under a legal basis you hold, and its node applies the rules
that bind it.

Mitz answers `Permit` or `Deny` per category. `Indeterminate`, a fault, a
status other than `200`, silence past `timeout` and an answer that does
not hold to the question are no decision: the members of that holder are
asked, and the failure is carried in `meta.federation.consent.error`. Mitz
3.8.2 §3.2.4.6 tells the data holder's own system to treat `Indeterminate`
under explicit consent as a `Deny`; the node is that system, and its own
Mitz check decides (N27). When
Mitz denies one holder and fails for another, the denied members are
`consent-denied`, the others are asked, and the failure is still carried.
`OPTIONS {base}/` declares the pre-filter as `"nl-gf-mitz"`.

