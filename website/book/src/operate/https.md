<!-- SPDX-FileCopyrightText: Cadasto B.V. -->
<!-- SPDX-License-Identifier: BUSL-1.1 -->

# Serve it over HTTPS

A proxy in front of the operator console ends TLS. The console itself serves
plain HTTP and has no TLS setting of its own. The gateway can end TLS itself
([The listener's TLS](listener-tls.md)), and behind the proxy it does not
have to.

## With Docker: the Caddy overlay

Download `compose.caddy.yaml` and `Caddyfile` from the release beside the
gateway's `compose.yaml`, and set the gateway and the console up as
[the container page](container.md) and
[the console's page](operator-console.md#from-the-release-compose-file) say.
Then start both files:

```sh
docker compose -f compose.yaml -f compose.caddy.yaml up --wait
```

The console is at `https://localhost/` and the gateway's `{base}` is
`https://localhost/fed`. Caddy signs for localhost with a CA of its own,
which your browser does not know. Export its certificate to trust it:

```sh
docker compose -f compose.yaml -f compose.caddy.yaml \
  cp caddy:/data/caddy/pki/authorities/local/root.crt caddy-root.crt
```

For a public name, put these lines in a `.env` file beside the files. Caddy
then obtains the certificate and renews it. The name has to resolve to the
machine, and ports 80 and 443 have to be reachable from the internet.

```sh
FERROFED_HOST=gateway.example.org
FERROFED_BIND_HOST=0.0.0.0
FERROFED_CONSOLE__OIDC__REDIRECT_URI=https://gateway.example.org/auth/callback
FERROFED_CONSOLE__OIDC__POST_LOGOUT_REDIRECT_URI=https://gateway.example.org/signed-out
```

Register both addresses at the OpenID Provider: a sign-in comes back to the
first, a sign-out to the second.

In `ferrofed.toml`, name `https://<host>/fed` in `[auth]` as the audience and
`https://<host>/fed/.well-known/jwks.json` in `[signing] jwks_uri`.

What the overlay sets:

- **Ports.** Caddy publishes 80 and 443, and no other service publishes a
  port. The gateway and the console listen on `127.0.0.1` inside Caddy's
  network namespace.
- **The proxy's rights.** Caddy runs as an ordinary user without a
  capability.
- **Paths.** The gateway answers below `/fed`. Its health routes name its
  dependencies, so Caddy refuses them.
- **Forwarded headers.** Caddy replaces the `X-Forwarded-*` headers a client
  sends with its own. The gateway and the console believe them from
  `127.0.0.1` alone.
- **Cookies.** The console's cookies are `Secure` and carry the `__Host-`
  prefix.
- **The log.** Caddy writes no access log and no line of a failed request,
  because both name an address, and an address can name a patient.

## With another proxy

An nginx, a load balancer or a Kubernetes ingress in front of the console has
to do the same. [A production deployment](production.md) carries an nginx
configuration for the gateway.

- End TLS, and send `http` on to `https`.
- Pass the `Host` header on unchanged. The console refuses a host that is
  not the one of `APP_URL`.
- Set `X-Forwarded-For` and `X-Forwarded-Proto`, and drop what the client
  sent under those names. The console reads no other
  forwarded header.
- Be the only way in. The hop behind the proxy is plain HTTP and carries
  session cookies.
- Keep the address of a request out of its log.

Then name the proxy in the console's file, by its address or its network:

```toml
[server]
trusted_proxies = ["10.0.0.5"]
```

The list is empty by default, and a forwarded header from any other address is
ignored. Without the entry the console takes every request for plain `http`,
and a refused form does not go back to its own page. Never name a network
that clients are in: whoever is in the list can claim any address.

## The operator's address in the access record

The gateway's access record names the address a call came from. The console
calls the gateway from its own machine, so it passes the operator's address
on in `X-Forwarded-For`. The gateway believes it when its own
`[server] trusted_proxies` holds the console and `forwarded_header` is
`x-forwarded-for`, as the overlay sets both. The record then holds what the
console states. Without the entry it holds the console's own address.
