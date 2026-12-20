- The operator console has an Audit trail page: every access and operator
  action the gateway reads back from its Audit Record Repository, newest
  first, by a range of days in the operator's time zone and filters by
  kind, outcome and purpose of use, each record opening in a sheet from the
  address with a link to its query and Copy as JSON. A range of more than
  10,000 records asks for a shorter one, and a gateway that keeps no trail
  says where its records go. Export downloads the records the range and the
  filters admit, at most 10,000, as one JSON document carrying only what
  the gateway's allow-list lets out (#2448).
