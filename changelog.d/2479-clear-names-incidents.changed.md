- A clear of an `ehr_id` names, in `incidents`, the sequence of every
  incident the replica keeps about that `ehr_id`, in its answer and in the
  `cleared` list of `GET {base}/operator/incidents`, so a reader tells an
  open incident from a resolved one without the `ehr_id` (#2479).
