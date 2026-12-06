- A PostgreSQL connection string to a host on the network sets
  `sslmode=verify-full` with `sslrootcert`, the PEM file of the CA the
  database's certificate chains to or `system` for the platform's roots.
  `[store]` refuses any other mode under every profile, and `[config] url`
  under the production profile, naming the key and the mode; `require`
  encrypts but verifies no certificate in libpq's terms. Replace
  `sslmode=require` with `sslmode=verify-full&sslrootcert=<path>` in the URL
  (or `sslmode=verify-full sslrootcert=<path>` in key/value pairs), and move
  the file `[store] ca_file` named into `sslrootcert`: a configuration that
  still sets `ca_file` is refused by name, naming `sslrootcert`. A loopback
  host or a Unix socket keeps any mode.
