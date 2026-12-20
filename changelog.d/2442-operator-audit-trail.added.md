- The operator surface reads the audit trail back from the Audit Record
  Repository: `GET {base}/operator/audit` answers a page of the gateway's
  records in a range, newest first, filtered by kind, outcome and purpose
  of use, and `GET {base}/operator/audit/{record_id}` one record. The
  gateway keeps no copy; a record leaves through an allow-list that never
  carries the patient, an `ehr_id`, the query or the identity of the
  person who asked. A gateway whose records go to the log or nowhere
  answers `not-kept`, and a repository that cannot be read answers
  `424 audit-trail-unavailable` (#2442).
- Every write action an operator runs on the admin listener is recorded in
  the Audit Record Repository as an ATNA Security Alert, naming the
  operator, the route and, for a configuration revision, its event and id;
  an action whose record has no room in the spool is refused
  `503 access-unrecorded` before it runs (#2442).
