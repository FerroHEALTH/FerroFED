- The gateway keeps a record of the consent pre-filter's decisions each
  replica made in the last 24 hours, at most 10,000, and the operator
  surface lists it: `GET {base}/operator/consent` answers a page of records,
  newest first, with `outcome`, `search` and `client` filters and the day's
  figures (decisions, each outcome, members excluded). A decision that
  denied every candidate is `refused`, one that denied some is `excluded`,
  and one whose denials an emergency purpose set aside is `emergency`. A
  record names the query id the query record shares, the caller's client and
  purposes of use, and the members by node id; it keeps no patient
  identifier (#2440).
