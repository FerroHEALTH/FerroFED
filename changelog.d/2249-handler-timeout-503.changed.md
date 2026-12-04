- A request whose handler runs past `server.request_timeout` is answered
  `503 Service Unavailable` with an `about:blank` RFC 9457 problem, where it
  was `408 Request Timeout` (RFC 9110 §15.6.4). `408` now answers only a
  request whose body had not arrived in time (RFC 9110 §15.5.9), so a
  client no longer reads a timed-out write as one it may repeat. The
  timeout `503` carries no `overloaded` code and is not counted as an
  overload refusal.
