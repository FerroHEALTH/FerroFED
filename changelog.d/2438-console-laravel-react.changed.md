- The operator console is rebuilt on Laravel for Rust 0.4.0, Inertia and
  React with FerroUI's `@ferrohealth/ui` 0.14.0: sign-in, the frame with its
  switcher, Help and the operator's menu, the dashboard of the nodes,
  services and open incidents, Preferences, Help and the not-found page.
  Each dashboard part reads the gateway on its own and draws a refusal as
  its failure, and no page shows an `ehr_id`. The image carries the pages'
  bundle beside the binary and needs `APP_KEY`; the console's `[server]`
  and `[admin]` sections are gone. The other operator pages are planned
  (#2436).
