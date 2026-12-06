- FerroFED reads `sslmode=verify-full` and `sslrootcert` in a PostgreSQL
  connection string, which its driver refused, and verifies the server's
  certificate chain and host name under them.
- The quickstart's two PostgreSQL servers serve TLS 1.3 alone under a
  development CA a one-shot `db-tls` service makes, and the FerroEHR nodes,
  their definitions services and FerroPIX connect with
  `sslmode=verify-full`; they reached their databases in the clear before.
- The quickstart's two PostgreSQL servers refuse a connection over the
  network without TLS (`hostnossl ... reject`) and take a SCRAM password
  under TLS; only the Unix socket inside each container is trusted.
