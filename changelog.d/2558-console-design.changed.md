- The console shows more of what the gateway knows (#2558). The Overview
  names the configuration revision that runs, who applied it and when, with
  the gateway's version and profile, and leads to adding an organisation.
  All nodes leads to adding a node to an organisation the console holds. The
  Consent page filters on the caller from the list of callers it holds
  decisions of. "What's new" in Help lists the changes of the release, where
  it showed the support period.
- `GET {base}/operator/trust` names the curve of an elliptic-curve key and
  the size of an RSA key, such as `EC P-256` and `RSA 4096`, where it gave
  the algorithm alone (#2558). `GET {base}/operator/consent` counts the kept
  decisions of each client in `summary.clients`.
