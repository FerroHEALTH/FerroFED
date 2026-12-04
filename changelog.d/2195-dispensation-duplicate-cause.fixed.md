- A received dispensation whose duplicate check the gateway could not run is
  refused with the status of the failure, a server error or the request's own
  refusal, in place of a fixed `503`, and the failure is logged with its
  cause and the request id. A member that does not answer still refuses it
  `503` or `504`, and nothing is written either way.
