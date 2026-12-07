- The refusal of `[store] ca_file` by name, the removal aid 0.0.25 shipped
  for one release, is deleted under the one-release rule, and
  `config::retired::PREPARING` moves to 0.0.26. A configuration that still
  sets `store.ca_file` is now refused as setting an unknown key;
  `sslrootcert` in `store.url` names the CA.
