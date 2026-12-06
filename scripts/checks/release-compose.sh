#!/usr/bin/env bash
# SPDX-FileCopyrightText: Cadasto B.V.
# SPDX-License-Identifier: BUSL-1.1
# The release compose guard (no specification governs this: our own design).
# Every release attaches deploy/compose/compose.yaml, ferrofed.toml and
# registry.toml under those names. This guard checks, over copies laid out as
# a downloader has them:
#
#   1. no compose file in the repository carries `build:`, because every one
#      runs the published image and only release-image.yml builds it, and no
#      committed configuration, compose, Kubernetes, script or book file
#      outside the tests reaches PostgreSQL on a host on the network without
#      `sslmode=verify-full`, or sets `unverified_transport = true`: `require`
#      encrypts and verifies no certificate (PostgreSQL 19 documentation,
#      section 32.19, Table 32.1), and a loopback host or a Unix socket crosses no
#      network;
#   2. Docker Compose renders the release compose file;
#   3. the stop_grace_period of the release compose file outlasts the drain
#      delay, the drain and the bindings' drain of the example's [server]
#      and [gateway] tables, each of which the example must set, the quickstart
#      compose.yaml's stop_grace_period outlasts those of
#      docker/quickstart/ferrofed.toml the same way, and the example
#      sends the access records of its registry to an Audit Record
#      Repository, never to the log target, which names no caller and no
#      patient (Regulation (EU) 2025/327 Annex II 3.2);
#   4. given a static Linux ferrofed binary, `ferrofed config check` accepts
#      the example ferrofed.toml and registry.toml exactly as attached, mounted
#      at the paths the rendered compose file mounts them, in the pinned base
#      image of docker/Dockerfile, with a synthetic file for each credential
#      the example names and a synthetic ES384 key for each signing or client
#      key; and
#      it refuses the same configuration once a member is left out of the
#      PIX Manager, naming that member, once the PIX Manager's credential
#      would travel over plain http, naming its URL key, and once its access
#      records go to the log target, naming audit.destination.
#
# Usage:
#   scripts/checks/release-compose.sh                  checks 1 to 3
#   scripts/checks/release-compose.sh <ferrofed binary> all four; the binary
#                                                      is a static Linux
#                                                      build for this host's
#                                                      architecture
#   scripts/checks/release-compose.sh --self-test      prove a missing tool
#                                                      is named, and the
#                                                      database rule
# Needs `docker compose` and `openssl`, and `jq` for check 4; a missing one is
# named, with how to install it, before any check runs. Exit 1 naming each
# failure; 0 otherwise.
set -euo pipefail
cd "$(dirname "$0")/../.."

readonly RELEASE=deploy/compose
readonly ASSETS="compose.yaml ferrofed.toml registry.toml"

# unverified_databases: reads file names on stdin and prints FILE:LINE: TEXT
# for each PostgreSQL connection to a host on the network short of
# sslmode=verify-full, a URL or libpq key/value pairs on one line, and each
# unverified_transport = true. A redacted URL (`***`) shows no connection.
unverified_databases() {
  local file
  while IFS= read -r file; do
    [[ -f "$file" ]] || continue
    perl -ne '
      my $local = qr{^(?:localhost|127\.0\.0\.1|\[::1\]|%2[Ff].*|/.*|)$};
      while (m{postgres(?:ql)?://([^\s"\x27`<>)]*)}g) {
        my $url = $1;
        next if $url =~ /\*\*\*/;
        (my $host = $url) =~ s{^[^@/?]*@}{};
        $host =~ s{[:/?].*$}{} unless $host =~ /^\[/;
        $host =~ s{^(\[[^\]]*\]).*$}{$1};
        next if $host =~ $local;
        print "$ARGV:$.: $_" unless $url =~ /[?&]sslmode=verify-full(?:&|$)/;
      }
      if (/\b(?:sslmode|dbname|user)\s*=/ and my ($host) = /(?:^|[\s"\x27])host=([^\s"\x27,]+)/) {
        my ($mode) = /\bsslmode\s*=\s*([\w-]+)/;
        print "$ARGV:$.: $_" unless defined $mode && $mode eq "verify-full" || $host =~ $local;
      }
      print "$ARGV:$.: $_" if /\bunverified_transport\s*=\s*true\b/;
      close ARGV if eof;
    ' "$file"
  done
}

# self_test: runs this guard with a PATH that lacks docker, then with stand-in
# docker and openssl and no jq, and holds each run to naming the missing tool;
# then holds unverified_databases to its refusals and passes.
self_test() {
  local work tool status out failed=0
  work="$(mktemp -d)"
  # shellcheck disable=SC2064 # expand $work now: the local is gone at EXIT.
  trap "rm -rf '$work'" EXIT
  mkdir "$work/bin"
  for tool in dirname sed; do
    ln -s "$(command -v "$tool")" "$work/bin/$tool"
  done
  printf '#!/bin/sh\nexit 0\n' > "$work/ferrofed"
  chmod +x "$work/ferrofed"
  # run WANT ARGS...: the guard over ARGS names WANT and exits 1.
  run() {
    local want="$1"
    shift
    status=0
    out="$(PATH="$work/bin" "$BASH" "$PWD/scripts/checks/release-compose.sh" "$@" 2>&1)" || status=$?
    if [[ "$status" -ne 1 ]] || ! grep -q -F "needs $want on PATH" <<< "$out"; then
      echo "release compose: self-test failed: without $want it exited $status, and said:" >&2
      while IFS= read -r line; do printf '  %s\n' "$line"; done <<< "$out" >&2
      failed=1
    fi
  }
  run docker
  for tool in docker openssl; do
    printf '#!/bin/sh\nexit 0\n' > "$work/bin/$tool"
    chmod +x "$work/bin/$tool"
  done
  run jq "$work/ferrofed"
  if grep -q -F 'needs docker' <<< "$out"; then
    echo "release compose: self-test failed: a docker on PATH is named as missing." >&2
    failed=1
  fi
  mkdir "$work/db"
  printf '%s\n' \
    'url = "postgres://u:p@db.example.org:5432/d?sslmode=require"' \
    'URL: postgresql://u:p@ferroehr-postgres:5432/d' \
    'url = "postgres://u:p@db.example.org/d?sslmode=verify-ca&sslrootcert=/ca.pem"' \
    'url = "host=db.example.org user=u sslmode=prefer"' \
    'unverified_transport = true' > "$work/db/refused.toml"
  printf '%s\n' \
    'url = "postgres://u:p@db.example.org:5432/d?sslmode=verify-full&sslrootcert=/ca.pem"' \
    'URL: postgresql://u:p@ferroehr-postgres:5432/d?sslrootcert=system&sslmode=verify-full' \
    "printf 'postgres://u:%s@127.0.0.1:%s/d?sslmode=require'" \
    'url = "postgres://u@localhost/d"' \
    'url = "postgres://u@[::1]:5432/d?sslmode=disable"' \
    'url = "postgres://u@%2Frun%2Fpostgresql/d"' \
    'url = "host=/run/postgresql user=u sslmode=disable"' \
    'url = "host=db.example.org user=u sslmode=verify-full sslrootcert=system"' \
    'shown as postgres://***@db.example.org:5432/d?***' \
    'unverified_transport = false' > "$work/db/passed.toml"
  local found
  found="$(unverified_databases <<< "$work/db/refused.toml" | wc -l | tr -d ' ')"
  if [[ "$found" -ne 5 ]]; then
    echo "release compose: self-test failed: $found of 5 unverified database lines were named." >&2
    failed=1
  fi
  found="$(unverified_databases <<< "$work/db/passed.toml")"
  if [[ -n "$found" ]]; then
    echo "release compose: self-test failed: a verified or local database was named:" >&2
    printf '  %s\n' "$found" >&2
    failed=1
  fi
  if [[ "$failed" -ne 0 ]]; then
    exit 1
  fi
  echo "release compose: self-test OK (4 cases)."
}

case "$#" in
  0) binary="" ;;
  1) binary="$1" ;;
  *)
    sed -n '/^# Usage:/,/^# Needs/p' "$0" >&2
    exit 2
    ;;
esac
if [[ "$binary" == "--self-test" ]]; then
  self_test
  exit 0
fi
if [[ -n "$binary" ]] && [[ ! -x "$binary" ]]; then
  echo "::error::$binary is not an executable ferrofed binary." >&2
  exit 2
fi

# need TOOL HOW: names TOOL and how to install it when it is not on PATH.
missing=0
need() {
  local tool="$1" how="$2"
  if ! command -v "$tool" > /dev/null 2>&1; then
    echo "::error::release compose needs $tool on PATH; $how" >&2
    missing=1
  fi
}
need docker "install Docker Engine with the Compose plugin, or Docker Desktop (https://docs.docker.com/get-started/get-docker/)"
need openssl "install OpenSSL (brew install openssl, or apt-get install openssl)"
if [[ -n "$binary" ]]; then
  need jq "install jq (brew install jq, or apt-get install jq)"
fi
if [[ "$missing" -ne 0 ]]; then
  exit 1
fi

fail=0
bad() {
  echo "::error::$1" >&2
  fail=1
}

echo "== no compose file builds the image"
built=0
while IFS= read -r file; do
  [[ -n "$file" ]] || continue
  if grep -n -E '^[[:space:]]*build:' "$file" >&2; then
    bad "$file carries build:; every compose file runs the published image, which only release-image.yml builds"
    built=1
  fi
done < <(git ls-files -- '*compose*.yaml' '*compose*.yml' ':(exclude)docs/specs/**' ':(glob,exclude)**/vendor/**')
[[ "$built" -eq 0 ]] && echo "OK: no compose file carries build:"

echo "== every database on the network is verified"
unverified="$(git ls-files -- '*.toml' '*.yaml' '*.yml' '*.sh' '*.md' '*.env' '*.json' \
  ':(exclude)docs/specs/**' ':(glob,exclude)**/vendor/**' ':(glob,exclude)app/*/tests/**' \
  ':(exclude)tools/ferrofed-testkit/**' ':(exclude)CHANGELOG.md' ':(exclude)changelog.d/**' \
  ':(exclude).claude/**' ':(exclude)scripts/checks/release-compose.sh' | unverified_databases)"
if [[ -n "$unverified" ]]; then
  printf '%s\n' "$unverified" >&2
  bad "a committed file reaches PostgreSQL on a host on the network short of sslmode=verify-full, or sets unverified_transport = true; set sslmode=verify-full with sslrootcert"
else
  echo "OK: every PostgreSQL connection to a host on the network sets sslmode=verify-full"
fi

if ! docker compose version; then
  echo "::error::release compose needs the Docker Compose plugin (docker compose); install it with Docker Engine, or use Docker Desktop (https://docs.docker.com/compose/install/)" >&2
  exit 1
fi

# The downloader's directory: the three assets, byte for byte, and secrets/.
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
for asset in $ASSETS; do
  cp "$RELEASE/$asset" "$work/$asset"
done
mkdir "$work/secrets"
# A synthetic value for every credential file the example names.
while IFS= read -r secret; do
  printf 'synthetic-%s\n' "$secret" > "$work/secrets/$secret"
done < <(sed -nE 's|^[a-z_]+_file[[:space:]]*=[[:space:]]*"/run/secrets/ferrofed/([^"]+)"[[:space:]]*$|\1|p' "$work/ferrofed.toml")
# A signing key and a grant's client key are read as keys, so each key_file and
# private_key_file holds a synthetic ES384 key.
while IFS= read -r key; do
  openssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:P-384 \
    -out "$work/secrets/$key" 2> /dev/null ||
    bad "a synthetic signing key could not be generated for $key"
done < <(sed -nE 's|^(private_)?key_file[[:space:]]*=[[:space:]]*"/run/secrets/ferrofed/([^"]+)"[[:space:]]*$|\2|p' "$work/ferrofed.toml")
chmod -R a+rX "$work"

echo "== the release compose file renders"
if rendered="$(docker compose --project-directory "$work" -f "$work/compose.yaml" config --format json)"; then
  echo "OK: $RELEASE/compose.yaml renders"
else
  bad "$RELEASE/compose.yaml does not render"
  rendered=""
fi

echo "== the stop grace period covers the drain delay, the drain and the bindings' drain"
# server_ms FILE KEY: KEY's duration in the [server] or [gateway] table of
# FILE in milliseconds, as `"30s"` reads (ms, s, min, h or d); empty when it
# is unset, and the duration as written when it takes no such unit.
server_ms() {
  local file="$1" key="$2"
  awk -v key="$key" '
    /^\[/ { inside = ($0 == "[server]" || $0 == "[gateway]"); next }
    inside && $1 == key && $2 == "=" {
      value = $3
      gsub(/"/, "", value)
      if (match(value, /^[0-9]+/)) {
        amount = substr(value, 1, RLENGTH)
        unit = substr(value, RLENGTH + 1)
        factor["ms"] = 1; factor["s"] = 1000; factor["min"] = 60000
        factor["h"] = 3600000; factor["d"] = 86400000
        if (unit in factor) { printf "%d\n", amount * factor[unit]; exit }
      }
      print value
      exit
    }
  ' "$file"
}
# grace_covers FILE GRACE: whether a grace period of GRACE seconds outlasts
# the drain delay, the drain and the bindings' drain FILE sets, printing the
# arithmetic or the reason it does not. It copies no default from the code,
# so FILE must set all three.
grace_covers() {
  local file="$1" grace="$2" key unset_keys="" delay shutdown bindings
  for key in drain_delay shutdown_timeout bindings_drain_timeout; do
    [[ -n "$(server_ms "$file" "$key")" ]] || unset_keys="$unset_keys $key"
  done
  delay="$(server_ms "$file" drain_delay)"
  shutdown="$(server_ms "$file" shutdown_timeout)"
  bindings="$(server_ms "$file" bindings_drain_timeout)"
  if [[ -n "$unset_keys" ]]; then
    echo "the configuration leaves$unset_keys unset in [server] and [gateway]; this guard reads each from the configuration and copies no default from the code"
    return 1
  elif ! [[ "$delay$shutdown$bindings" =~ ^[0-9]+$ ]] || ! [[ "$grace" =~ ^[0-9]+$ ]]; then
    echo "the drain timeouts are not whole numbers, or the grace period is not in whole seconds"
    return 1
  elif ((grace * 1000 <= delay + shutdown + bindings)); then
    echo "a grace period of $grace s does not outlast drain_delay ($delay) plus shutdown_timeout ($shutdown) plus bindings_drain_timeout ($bindings)"
    return 1
  fi
  echo "a grace period of $grace s outlasts the $delay ms delay, the $shutdown ms drain and the $bindings ms bindings' drain"
}
# grace_holds COMPOSE CONFIG: the stop_grace_period of COMPOSE outlasts the
# timeouts of CONFIG, the configuration it mounts; and the check has teeth: a
# grace period of one second, and CONFIG without its bindings' drain budget,
# each fail it.
grace_holds() {
  local compose="$1" config="$2" grace out unbudgeted
  unbudgeted="$work/unbudgeted-$(basename "$(dirname "$config")").toml"
  grace="$(sed -nE 's/^[[:space:]]+stop_grace_period: ([0-9]+)s$/\1/p' "$compose")"
  if out="$(grace_covers "$config" "$grace")"; then
    echo "OK: $compose stop_grace_period: $out"
  else
    bad "$compose stop_grace_period: $out"
  fi
  grep -v '^bindings_drain_timeout[[:space:]]' "$config" > "$unbudgeted" || true
  if grace_covers "$config" 1 > /dev/null; then
    bad "the grace check accepts a grace period of one second over $config"
  elif cmp -s "$config" "$unbudgeted"; then
    bad "$config sets no [gateway] bindings_drain_timeout to remove"
  elif grace_covers "$unbudgeted" "$grace" > /dev/null; then
    bad "the grace check accepts $config with bindings_drain_timeout unset"
  else
    echo "OK: a short grace period and an unset budget each fail the grace check over $config"
  fi
}
grace_holds "$RELEASE/compose.yaml" "$RELEASE/ferrofed.toml"
# The quickstart is no release asset, and its grace period is held the same way.
grace_holds compose.yaml docker/quickstart/ferrofed.toml

echo "== the access log names the caller and the patient"
# audit_destination FILE: the destination key of FILE's [audit] table.
audit_destination() {
  local file="$1"
  awk '
    /^\[/ { inside = ($0 == "[audit]"); next }
    inside && $1 == "destination" && $2 == "=" { print $3; exit }
  ' "$file"
}
destination="$(audit_destination "$RELEASE/ferrofed.toml")"
if ! grep -qE '^\[registry(\.[a-z]+)?\]$' "$RELEASE/ferrofed.toml"; then
  echo "OK: the example configures no registry, so it records no access"
elif [[ "$destination" != '"repository"' ]]; then
  bad "$RELEASE/ferrofed.toml configures a registry and sends its access records to ${destination:-nowhere}; it needs [audit] destination = \"repository\""
else
  echo "OK: the example sends its access records to an Audit Record Repository"
fi

if [[ -z "$binary" ]]; then
  echo "no ferrofed binary given: config check skipped"
elif [[ -n "$rendered" ]]; then
  echo "== config check over the attached examples"
  # The image the gateway runs in is the Dockerfile's last stage.
  base="$(sed -nE 's|^FROM[[:space:]]+([^[:space:]]+).*|\1|p' docker/Dockerfile | tail -n1)"
  config="$(jq -r '.services.ferrofed.environment.FERROFED_CONFIG // empty' <<< "$rendered")"
  mounts=()
  while IFS= read -r mount; do
    mounts+=(--volume "$mount")
  done < <(jq -r '.services.ferrofed.volumes[] | select(.type == "bind") | "\(.source):\(.target):ro"' <<< "$rendered")
  # check: runs config check as the image does, read-only and unprivileged,
  # with no audit-spool volume, since config check writes nothing.
  check() {
    docker run --rm --read-only --user 65532:65532 --cap-drop ALL \
      --security-opt no-new-privileges:true --network none \
      --env FERROFED_CONFIG="$config" \
      --volume "$(cd "$(dirname "$binary")" && pwd)/$(basename "$binary"):/usr/local/bin/ferrofed:ro" \
      ${mounts[@]+"${mounts[@]}"} --entrypoint /usr/local/bin/ferrofed "$base" config check
  }
  docker pull --quiet "$base" > /dev/null
  if [[ -z "$config" ]] || [[ "${#mounts[@]}" -eq 0 ]]; then
    bad "the rendered compose file names no FERROFED_CONFIG or no bind mount"
  elif out="$(check 2>&1)"; then
    echo "OK: $out"
  else
    bad "ferrofed config check refuses the attached examples: $out"
  fi
  # The check has teeth: a member the PIX Manager does not resolve is refused.
  # Rewritten in place, so the mounted file keeps its inode.
  sed '/^"node-b" = /d' "$work/ferrofed.toml" > "$work/refused.toml"
  cat "$work/refused.toml" > "$work/ferrofed.toml"
  if out="$(check 2>&1)"; then
    bad "ferrofed config check accepts a PIX Manager that resolves only one of two members"
  elif ! grep -q 'node-b' <<< "$out"; then
    bad "ferrofed config check refuses a missing member without naming it: $out"
  else
    echo "OK: a member no PIX Manager resolves is refused by name"
  fi
  # A credential sent over plain http is refused under the production profile.
  # The http URL is the refused input under test; nothing connects to it.
  sed -E 's|^url = "https://(pix\.[^"]*)"$|url = "http://\1"|' "$RELEASE/ferrofed.toml" > "$work/refused.toml"
  cat "$work/refused.toml" > "$work/ferrofed.toml"
  if cmp -s "$RELEASE/ferrofed.toml" "$work/ferrofed.toml"; then
    bad "the example names no https PIX Manager URL to rewrite"
  elif out="$(check 2>&1)"; then
    bad "ferrofed config check accepts a PIX Manager credential sent over plain http"
  elif ! grep -qF 'pixm.manager[0].endpoint.url' <<< "$out"; then
    bad "ferrofed config check refuses a cleartext credential without naming its key: $out"
  else
    echo "OK: a credential sent over plain http is refused by key"
  fi
  # The access records of a registry sent to the log target are refused.
  awk '
    /^\[audit\.repository(\.[a-z_.]+)?\]$/ { skip = 1; next }
    /^\[/ { skip = 0 }
    skip { next }
    $1 == "destination" && $2 == "=" { print "destination = \"log\""; next }
    { print }
  ' "$RELEASE/ferrofed.toml" > "$work/refused.toml"
  cat "$work/refused.toml" > "$work/ferrofed.toml"
  if [[ "$(audit_destination "$work/ferrofed.toml")" != '"log"' ]]; then
    bad "the example names no [audit] destination to rewrite"
  elif out="$(check 2>&1)"; then
    bad "ferrofed config check accepts the access records of a registry sent to the log target"
  elif ! grep -qF 'audit.destination' <<< "$out"; then
    bad "ferrofed config check refuses destination = \"log\" without naming audit.destination: $out"
  else
    echo "OK: the access records sent to the log target are refused by key"
  fi
fi

if [[ "$fail" -ne 0 ]]; then
  echo "release compose: FAILED" >&2
  exit 1
fi
echo "release compose: OK"
