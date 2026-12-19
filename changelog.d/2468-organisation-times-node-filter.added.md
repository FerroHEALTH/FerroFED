- `GET {base}/operator/nodes` answers each organisation of the registry with
  the median and 95th percentile of its recent answer times, taken over the
  samples of every endpoint of its nodes, and `GET {base}/operator/queries`
  takes a `node` filter that lists only the queries whose answers name that
  member node (#2468).
