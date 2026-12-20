- The console sets how the gateway signs in to each endpoint. An
  organisation's Endpoints tab and a node's endpoints show each
  endpoint's base URL and its credentials (OAuth 2.0, mutual TLS, Basic,
  another scheme or none), and the Credentials sheet edits them: the
  method, the authorization server, the client id, the scope, binding
  tokens to the client certificate, and each secret as Keep, Set a value,
  Read from a file or Clear. A secret is written, never read back: the
  page names which secrets are set and nothing else. Saving writes a
  revision through `PUT /admin/config/credentials/{endpoint_id}`, keeping
  every key the sheet does not draw as it was; choosing None removes the
  section through `POST .../remove`. Credentials the configuration file
  provides are shown read-only. The organisation's new Routing tab lists
  each `creating_system_id` that routes to its nodes, with the endpoint it
  goes through and how the route was made (#2469).
