- A client FerroFED builds over the rustls defaults (the store's PostgreSQL
  client, the Nuts grant, the conformance run and the console's client of
  the gateway) falls back to X25519 again with a peer that lacks
  X25519MLKEM768. rustls 0.23.48 orders its default groups P-384 before
  X25519, so these clients had agreed on P-384. The store takes the
  `ferrohealth-server` provider, and both binaries install it as the rustls
  process default.
