#!/bin/sh
# SPDX-FileCopyrightText: Cadasto B.V.
# SPDX-License-Identifier: BUSL-1.1
#
# The quickstart databases' TLS (compose.yaml, the `db-tls` service), run once
# by each `docker compose up` with no network. It makes a development CA, NOT
# for anything real, and with it one server certificate per PostgreSQL service,
# whose subjectAltName is that service's name, so a client that sets
# sslmode=verify-full and names the CA as its sslrootcert verifies the chain and
# the host name (PostgreSQL 19 documentation, section 32.19, Table 32.1). Each
# certificate and its key go onto the service's own volume, the key at 0600
# owned by the image's postgres user as the server asks (section 18.9.1); the
# CA's certificate goes onto the db-ca volume the clients mount; the CA's key is
# discarded. Certificates already on the volumes are kept. No specification
# governs the rest: our own design.
#
#   db-tls.sh SERVICE...   e.g. db-tls.sh ferroehr-postgres ferropix-postgres
#
# Each SERVICE writes to /tls/SERVICE, and the CA to /ca/ca.pem. Every run
# also copies /pg_hba.conf, the client authentication that refuses a
# connection without TLS, to /tls/SERVICE/pg_hba.conf.
set -eu

for service in "$@"; do
  mkdir -p "/tls/$service"
  cp -f /pg_hba.conf "/tls/$service/pg_hba.conf"
  chmod 0644 "/tls/$service/pg_hba.conf"
done

# The uid and gid of the postgres user in the official PostgreSQL image, on
# which both database images build.
owner=999:999

done_already=1
for service in "$@"; do
  [ -f "/tls/$service/server.crt" ] && [ -f "/tls/$service/server.key" ] || done_already=0
done
if [ "$done_already" = 1 ] && [ -f /ca/ca.pem ]; then
  echo "db-tls: certificates in place"
  exit 0
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -days 3650 \
  -subj /CN=ferrofed-quickstart-db-ca -keyout "$work/ca-key.pem" -out "$work/ca.pem" 2> /dev/null
serial=1
for service in "$@"; do
  serial=$((serial + 1))
  openssl req -new -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes \
    -subj "/CN=$service" -keyout "$work/$service.key" -out "$work/$service.csr" 2> /dev/null
  printf '%s\n' "subjectAltName = DNS:$service" 'basicConstraints = critical, CA:FALSE' \
    'keyUsage = critical, digitalSignature' 'extendedKeyUsage = serverAuth' > "$work/$service.ext"
  openssl x509 -req -in "$work/$service.csr" -CA "$work/ca.pem" -CAkey "$work/ca-key.pem" \
    -set_serial "$serial" -days 3650 \
    -extfile "$work/$service.ext" -out "$work/$service.crt" 2> /dev/null
  mkdir -p "/tls/$service"
  cp -f "$work/$service.crt" "/tls/$service/server.crt"
  cp -f "$work/$service.key" "/tls/$service/server.key"
  # chmod before chown: once postgres owns a file, root holds no CAP_FOWNER to
  # change its mode.
  chmod 0644 "/tls/$service/server.crt"
  chmod 0600 "/tls/$service/server.key"
  chown "$owner" "/tls/$service/server.crt" "/tls/$service/server.key"
  echo "db-tls: a certificate for $service"
done
cp -f "$work/ca.pem" /ca/ca.pem
chmod 0444 /ca/ca.pem
