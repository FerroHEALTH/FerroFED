#!/usr/bin/env bash
# SPDX-FileCopyrightText: Cadasto B.V.
# SPDX-License-Identifier: BUSL-1.1
#
# tour.sh: the compose quickstart the README shows, as one script (no
# specification governs this: our own design, after FerroPIX's tour).
#
#   scripts/quickstart/tour.sh               run the quickstart against compose.yaml
#   scripts/quickstart/tour.sh --self-test   check the README's copy of each step
#
# The README shows the commands between each `ANCHOR:` and `ANCHOR_END:` line,
# each fenced block under a `<!-- tour:<anchor> -->` line, and the
# release-compose job of ci.yml runs this script over the gateway the change
# builds, so a command the README shows is a command CI ran. GitHub renders no
# include, so --self-test refuses a README copy that differs from the script
# by a byte, and an anchor the README lacks. The head of compose.yaml and two
# pages of the book show the steps too, and --self-test holds them the same way.
#
# It runs the repository's compose.yaml, the file each release attaches:
# writes the gateway's signing key, starts the gateway beside four FerroEHR
# nodes and FerroPIX, which compose seeds with synthetic patients, asks the
# development issuer for a token and sends the gateway one federated query,
# which must answer complete with a composition from each node, and checks
# FerroPIX hands its audit records to the audit sink. Run it beside
# compose.yaml with docker compose, curl, jq and openssl.
# `docker compose down --volumes` removes what it started.

set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
readonly SELF=scripts/quickstart/tour.sh

# anchor_body NAME: the lines between `# ANCHOR: NAME` and its end.
anchor_body() {
  local name="$1"
  awk -v name="$name" '$0 == "# ANCHOR_END: " name { p = 0 } p { print } $0 == "# ANCHOR: " name { p = 1 }' "$SELF"
}

# readme_body NAME: the fenced block under README.md's `<!-- tour:NAME -->`.
readme_body() {
  local name="$1"
  awk -v name="$name" '
    $0 == "<!-- tour:" name " -->" { want = 1; next }
    want && $0 == "```sh" { want = 0; p = 1; next }
    p && $0 == "```" { exit }
    p { print }' README.md
}

# holds_block FILE NAME [PREFIX]: FILE shows the anchor NAME whole and in order,
# each line after PREFIX.
holds_block() {
  local file="$1" name="$2" prefix="${3:-}" body
  body="$(anchor_body "$name" | sed "s|^|$prefix|")"
  [[ -n "$body" && $'\n'"$(cat "$file")"$'\n' == *$'\n'"$body"$'\n'* ]] && return 0
  echo "tour: self-test failed: $file does not show the anchor '$name' as $SELF holds it." >&2
  return 1
}

# self_test: every anchor opens and closes once, README.md shows every anchor
# but `new-key` as the script holds it and no anchor the script lacks, and
# compose.yaml and the book show `start` and `new-key` the same way.
self_test() {
  cd "$root"
  bash -n "$SELF" || { echo "tour: self-test failed: $SELF does not parse." >&2; exit 1; }
  local opened closed failed=0 name
  opened="$(sed -n 's/^# ANCHOR: \([a-z-]*\)$/\1/p' "$SELF" | sort)"
  closed="$(sed -n 's/^# ANCHOR_END: \([a-z-]*\)$/\1/p' "$SELF" | sort)"
  if [[ -z "$opened" || "$opened" != "$closed" ]]; then
    echo "tour: self-test failed: the ANCHOR and ANCHOR_END lines do not pair up." >&2
    failed=1
  fi
  if [[ "$(uniq -d <<< "$opened")" != "" ]]; then
    echo "tour: self-test failed: an anchor is opened twice." >&2
    failed=1
  fi
  while IFS= read -r name; do
    [[ -z "$name" || "$name" == new-key ]] && continue
    if ! grep -qx "<!-- tour:$name -->" README.md; then
      echo "tour: self-test failed: README.md shows no copy of the anchor '$name'." >&2
      failed=1
    elif [[ "$(readme_body "$name")" != "$(anchor_body "$name")" ]]; then
      echo "tour: self-test failed: README.md's copy of the anchor '$name' differs from $SELF." >&2
      failed=1
    fi
  done <<< "$opened"
  while IFS= read -r name; do
    [[ -z "$name" ]] && continue
    if ! grep -qx "$name" <<< "$opened"; then
      echo "tour: self-test failed: README.md shows the anchor '$name', which $SELF lacks." >&2
      failed=1
    fi
  done < <(sed -n 's/^<!-- tour:\([a-z-]*\) -->$/\1/p' README.md)
  holds_block compose.yaml start '#   ' || failed=1
  holds_block website/book/src/operate/container.md start || failed=1
  holds_block website/book/src/operate/container.md new-key || failed=1
  holds_block website/book/src/tutorials/first-federated-query.md start || failed=1
  [[ "$failed" == 0 ]] || exit 1
  echo "tour: self-test OK."
}

if [[ "${1:-}" == --self-test ]]; then
  self_test
  exit 0
elif [[ $# -gt 0 ]]; then
  echo "usage: $0 [--self-test]" >&2
  exit 2
fi

cd "$root"

# A tour is a throwaway run, never an installation, so it sends no usage
# report; `docker compose up` by hand leaves it on.
export FERROFED__USAGE_REPORT__ENABLED=false

# ANCHOR: start
mkdir -p secrets && chmod 700 secrets
openssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:P-384 -out secrets/signing-key.pem
chmod 644 secrets/signing-key.pem
docker compose up --wait
# ANCHOR_END: start

# ANCHOR: query
token="$(curl --fail-with-body -s http://127.0.0.1:8190/quickstart/token \
  -d grant_type=client_credentials -d client_id=quickstart-client -d client_secret=any \
  | jq -er .access_token)"
curl --fail-with-body -s http://127.0.0.1:8080/v1/query/aql \
  -H "Authorization: Bearer $token" \
  -H 'Content-Type: application/json' -d @- <<'EOF' | jq -e '.meta.federation.complete and (.rows | length) == 4'
{"q": "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c WHERE e/ehr_status/subject/external_ref/id/value = 'ffd-test-0001' AND e/ehr_status/subject/external_ref/namespace = 'urn:oid:2.999.1.1'"}
EOF
# ANCHOR_END: query

# FerroPIX audited the query's ITI-83 and the seed's feed, and its forwarder
# hands each record to the audit sink, which logs one line per record it took.
# Without a repository FerroPIX's spool fills and it refuses every request
# (#2286).
delivered=0
for _ in $(seq 1 30); do
  if grep -q ' POST /fhir/AuditEvent 201$' < <(docker compose logs --no-log-prefix ferropix-audit 2> /dev/null); then
    delivered=1
    break
  fi
  sleep 1
done
if ((delivered == 0)); then
  echo "tour: FerroPIX delivered no audit record to the ferropix-audit sink in 30 s." >&2
  exit 1
fi
# The commands for a key other users could read: afterwards the gateway answers
# with another key in its JWK Set.
jwks() { curl --fail -s http://127.0.0.1:8080/.well-known/jwks.json | jq -ec '[.keys[].kid] | sort'; }
old_keys="$(jwks)"
# ANCHOR: new-key
chmod 700 secrets
openssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:P-384 -out secrets/signing-key.pem
chmod 644 secrets/signing-key.pem
docker compose restart ferrofed
# ANCHOR_END: new-key
new_keys=""
for _ in $(seq 1 60); do
  new_keys="$(jwks)" && break
  sleep 1
done
if [[ -z "$new_keys" || "$new_keys" == "$old_keys" ]]; then
  echo "tour: the gateway does not publish the new signing key: before $old_keys, after $new_keys." >&2
  exit 1
fi
echo "tour: every step answered as the README describes."
