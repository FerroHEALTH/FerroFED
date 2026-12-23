- A query and a stored query run from the operator console reach the gateway
  (#2569). From v0.0.27 on the console asked for them, for each member's copy
  of a stored query and for saving a new version at `{base}/query` and
  `{base}/definition`, where the gateway serves them below `{base}/v1`, so
  each answered `404`.
