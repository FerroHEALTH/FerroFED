#!/usr/bin/env bash
# SPDX-FileCopyrightText: Cadasto B.V.
# SPDX-License-Identifier: BUSL-1.1
# The HTTPS overlay of the release compose file, checked end to end (no
# specification governs this: our own design).
#
#   LANE_DIR=<directory> scripts/checks/https-overlay.sh <ferrofed> <ferrofed-console>
#
# The two binaries are static Linux builds for this host's architecture, and
# the console's pages are built under app/ferrofed-console/public/. It lays
# deploy/compose/ out as a downloader has it, with a synthetic file for each
# secret, builds both images from the binaries, starts compose.yaml with
# compose.caddy.yaml on localhost and a test OpenID Provider beside it, and
# checks what the book's page promises: the console and the gateway answer
# over HTTPS, the plain ports are closed, http goes on to https, an operator
# signs in, the console's cookies are Secure, a refused form goes back to its
# own page over https, and no log names an address. It needs docker with
# compose, curl, jq and openssl, no dist/ directory in the checkout, and
# ports 80, 443 and 8190 free. Its logs go to LANE_DIR.
set -euo pipefail
cd "$(dirname "$0")/../.."

[[ "$#" -eq 2 ]] || {
  echo "usage: LANE_DIR=<directory> scripts/checks/https-overlay.sh <ferrofed> <ferrofed-console>" >&2
  exit 2
}
gateway=$1 console=$2
: "${LANE_DIR:?the run directory}"
mkdir -p "$LANE_DIR"

fail() {
  echo "::error::https overlay: $*" >&2
  exit 1
}

[[ -e dist ]] && fail "a dist/ directory exists in the checkout; this run makes its own"
[[ -f app/ferrofed-console/public/build/manifest.json ]] || fail "the console's pages are not built"
case "$(uname -m)" in
  x86_64) arch=amd64 ;;
  aarch64 | arm64) arch=arm64 ;;
  *) fail "no image architecture for $(uname -m)" ;;
esac
# shellcheck disable=SC2016 # the backticks of a Markdown table cell, matched as text
provider="$(sed -nE 's/^\| Quickstart FerroPIX token issuer image \| `([^`]+)`.*/\1/p' docs/VERSIONS.md)"
[[ -n "$provider" ]] || fail "docs/VERSIONS.md pins no token issuer image"

export FERROFED_VERSION=https-check FERROFED__USAGE_REPORT__ENABLED=false
work="$(mktemp -d)"
compose=(docker compose --project-directory "$work" -f "$work/compose.yaml"
  -f "$work/compose.caddy.yaml" -f "$work/provider.yaml")
cleanup() {
  "${compose[@]}" logs --no-color > "$LANE_DIR/compose.log" 2>&1 || true
  "${compose[@]}" down --volumes --remove-orphans > /dev/null 2>&1 || true
  rm -rf "$work" dist
}
trap cleanup EXIT

echo "== the images, from this checkout"
mkdir -p "dist/linux_$arch" "dist/console/linux_$arch/resources"
install -m 0755 "$gateway" "dist/linux_$arch/ferrofed"
install -m 0755 "$console" "dist/console/linux_$arch/ferrofed-console"
cp -R app/ferrofed-console/public "dist/console/linux_$arch/public"
cp -R app/ferrofed-console/resources/views "dist/console/linux_$arch/resources/views"
docker build --quiet -f docker/Dockerfile -t "ghcr.io/ferrohealth/ferrofed:$FERROFED_VERSION" . > /dev/null
docker build --quiet -f docker/console/Dockerfile -t "ghcr.io/ferrohealth/ferrofed-console:$FERROFED_VERSION" . > /dev/null

# The downloader's directory, with a synthetic value for every credential file
# the example names and a synthetic ES384 key for every key file.
for asset in compose.yaml compose.caddy.yaml Caddyfile ferrofed.toml registry.toml; do
  cp "deploy/compose/$asset" "$work/$asset"
done
mkdir "$work/secrets"
while IFS= read -r secret; do
  printf 'synthetic-%s\n' "$secret" > "$work/secrets/$secret"
done < <(sed -nE 's|^[a-z_]+_file[[:space:]]*=[[:space:]]*"/run/secrets/ferrofed/([^"]+)".*$|\1|p' "$work/ferrofed.toml")
while IFS= read -r key; do
  openssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:P-384 -out "$work/secrets/$key" 2> /dev/null
done < <(sed -nE 's|^(private_)?key_file[[:space:]]*=[[:space:]]*"/run/secrets/ferrofed/([^"]+)".*$|\2|p' "$work/ferrofed.toml")
printf 'synthetic-console-secret' > "$work/secrets/console_oidc_client_secret"
printf 'APP_KEY=base64:%s\n' "$(openssl rand -base64 32)" > "$work/secrets/console.env"
chmod -R a+rX "$work"
# A provider that signs the test operator in at once, on loopback in the
# namespace the console shares, where the browser reaches it too.
cat > "$work/provider.yaml" << YAML
services:
  caddy:
    ports:
      - "127.0.0.1:8190:8190"
  provider:
    image: $provider
    network_mode: service:caddy
    environment:
      SERVER_PORT: "8190"
      JSON_CONFIG: '{"interactiveLogin":false}'
YAML
export FERROFED_CONSOLE__OIDC__ISSUER=http://localhost:8190/operators
export FERROFED_CONSOLE__OIDC__CLIENT_ID=ferrofed-console
export FERROFED_CONSOLE__OIDC__CLIENT_SECRET_FILE=/run/secrets/console_oidc_client_secret
export FERROFED_CONSOLE__OIDC__REDIRECT_URI=https://localhost/auth/callback

echo "== the overlay starts"
"${compose[@]}" up --detach --quiet-pull > "$LANE_DIR/up.log" 2>&1 || fail "it did not come up ($LANE_DIR/up.log)"
for _ in $(seq 1 30); do
  "${compose[@]}" cp caddy:/data/caddy/pki/authorities/local/root.crt "$LANE_DIR/root.crt" \
    > /dev/null 2>&1 && break
  sleep 2
done
[[ -s "$LANE_DIR/root.crt" ]] || fail "Caddy made no CA for localhost"
export CURL_CA_BUNDLE="$LANE_DIR/root.crt"
[[ "$("${compose[@]}" exec -T caddy id -u)" = 65532 ]] || fail "Caddy does not run as an ordinary user"
for url in https://localhost/up https://localhost/fed/; do
  answered=false
  for _ in $(seq 1 60); do
    if curl -fsS -o /dev/null "$url" 2> /dev/null; then
      answered=true
      break
    fi
    sleep 2
  done
  [[ "$answered" = true ]] || fail "$url did not answer ($LANE_DIR/compose.log)"
  echo "OK: $url answers"
done

for closed in 8080 3000; do
  status=0
  curl -s -o /dev/null --max-time 5 "http://localhost:$closed/" || status=$?
  # NOTE: curl's manual, EXIT CODES: 7, "Failed to connect to host".
  [[ "$status" -eq 7 ]] || fail "port $closed is open beside Caddy (curl exit $status)"
done
[[ "$(curl -sS -o /dev/null -w '%{redirect_url}' http://localhost/help)" = https://localhost/help ]] ||
  fail "Caddy does not send http to https"
[[ "$(curl -sS -o /dev/null -w '%{http_code}' https://localhost/fed/health/dependencies)" = 403 ]] ||
  fail "the gateway's health route is reachable through Caddy"
echo "OK: no plain port is open, http goes on to https, and the health routes stay inside"

echo "== an operator signs in"
jar="$LANE_DIR/cookies.txt"
landed="$(curl -sSL -c "$jar" -b "$jar" -D "$LANE_DIR/headers.txt" -o "$LANE_DIR/page.html" \
  -w '%{http_code} %{url_effective}' 'https://localhost/login?return=%2Fpreferences')"
[[ "$landed" = "200 https://localhost/preferences" ]] || fail "the sign-in ended at '$landed'"
grep -qF '"component":"Preferences"' "$LANE_DIR/page.html" || fail "the signed-in page is not the operator's"
set_by_console="$(tr -d '\r' < "$LANE_DIR/headers.txt" | grep -i '^set-cookie: *\(__Host-ferrofed\|laravel\|XSRF\)' || true)"
[[ -n "$set_by_console" ]] || fail "the console set no cookie"
! grep -viE '; *secure' <<< "$set_by_console" > /dev/null || fail "a cookie of the console is not Secure"
echo "OK: the operator signs in over HTTPS, and the console's cookies are Secure"

back="$(curl -sS -b "$jar" -o /dev/null -w '%{redirect_url}' -X PUT \
  -H 'Sec-Fetch-Site: same-origin' -H 'X-Inertia: true' -H 'Content-Type: application/json' \
  -H 'Referer: https://localhost/preferences' -d '{"density":"invented"}' \
  'https://localhost/preferences?overlay-check=named-in-the-address')"
[[ "$back" = https://localhost/preferences ]] || fail "a refused form went to '$back'"
echo "OK: a refused form goes back to its own page over HTTPS"

for service in caddy console ferrofed; do
  "${compose[@]}" logs --no-color --no-log-prefix "$service" > "$LANE_DIR/$service.log" 2>&1
  ! grep -qE 'named-in-the-address|[?&](code|state)=' "$LANE_DIR/$service.log" ||
    fail "the log of $service names an address ($LANE_DIR/$service.log)"
done
echo "OK: no log names an address"
echo "https overlay: OK"
