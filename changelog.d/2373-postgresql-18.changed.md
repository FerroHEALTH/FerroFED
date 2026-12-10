- FerroFED's own store (`[store]`) and the shared revision store run on
  PostgreSQL 18 as well as 19, and each refuses a server older than 18
  before it migrates, naming the release it found. PostgreSQL 19 stays the
  default of the quickstart and the test suite; CI runs the store's
  container cases on 18 as well.
- The hot-path and loop budgets are measured and enforced on PostgreSQL 19;
  on PostgreSQL 18 their cases run and report their figures to the job
  summary without failing.
