- `[store] ca_file` is removed: the `sslrootcert` of the store's connection
  string names the CA file, or `system` for the platform's roots, beside
  `sslmode=verify-full`. This release refuses `ca_file` by name, naming
  `sslrootcert`; the next one refuses it as an unknown key.
