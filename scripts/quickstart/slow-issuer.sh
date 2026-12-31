#!/usr/bin/env bash
# SPDX-FileCopyrightText: Cadasto B.V.
# SPDX-License-Identifier: BUSL-1.1
#
# slow-issuer.sh: the quickstart starts when its development issuers answer
# late (no specification governs this: our own design; #2616).
#
#   scripts/quickstart/slow-issuer.sh
#
# Starts both issuers with a hundredth of a processor (slow-issuer.yaml beside
# this script), then the rest of compose.yaml with `--wait`, as the README
# does. The issuers get two processors once every database is healthy and
# LATE more seconds have passed, so whatever does not wait for its issuer has
# asked it by then. Run it after tour.sh, which writes ./secrets, on a
# quickstart that is down. `docker compose down --volumes` removes what it
# started.

set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/../.."

readonly LATE=30
export FERROFED__USAGE_REPORT__ENABLED=false

compose() {
  docker compose -f compose.yaml -f scripts/quickstart/slow-issuer.yaml "$@"
}

compose up --detach issuer ferropix-issuer
mapfile -t issuers < <(compose ps --quiet issuer ferropix-issuer)
[[ ${#issuers[@]} == 2 ]] || { echo "slow-issuer: expected two issuers, found ${#issuers[@]}." >&2; exit 1; }
compose up --detach --wait ferroehr-postgres ferropix-postgres

compose up --detach --wait &
readonly up=$!
sleep "$LATE"
if curl --fail --silent --max-time 5 --output /dev/null http://127.0.0.1:8190/quickstart/.well-known/oauth-authorization-server; then
  echo "slow-issuer: the issuer answered within $LATE seconds, so this run shows nothing." >&2
  exit 1
fi
docker update --cpus 2 "${issuers[@]}" > /dev/null
wait "$up"
echo "slow-issuer: the quickstart is up, with issuers that answered late."
