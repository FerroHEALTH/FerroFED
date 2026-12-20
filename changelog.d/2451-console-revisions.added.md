- The operator console has a Revisions page and a Resources and owners
  page, under Configuration in the sidebar. The Revisions page draws where
  the running revision stands, with Confirm and Roll back while it waits
  for its confirmation and Apply or Approve for the newest revision, the
  history of every revision, and the keys the opened revision changes
  against its base, with its download as TOML. Roll back restores the
  revision before the running one; Import saves a TOML file as a revision
  that is not applied. The Resources page lists every member, onward
  credential, binding section and stored-query version with its owner. A
  change saved on another page now points to the Revisions page to apply
  it (#2451).
