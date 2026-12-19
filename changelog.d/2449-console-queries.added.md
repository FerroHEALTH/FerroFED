- The operator console has its Queries pages. The query console runs an AQL
  query or a stored query as the signed-in operator through the gateway's
  ITS-REST face, with its parameters, the endpoints to ask, the dedup mode
  and best-effort completion, the query in the request body, and shows
  whether the answer is complete, each node's status, rows and time, the
  rows and the raw result set. The query log lists the gateway's query
  record with result and text filters, and a query's page shows each node's
  part, the time against the budget and the node AQL the gateway kept. The
  dashboard shows the queries of the last day, the median and 95th
  percentile answer time, the share of complete answers, the queries per
  hour, the newest queries and "Run a query" (#2449).
