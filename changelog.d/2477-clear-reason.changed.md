- The operator's clear of a held `ehr_id` collision,
  `POST /admin/ehr-ids/{ehr_id}/clear`, takes a body
  `{"reason": "<text>"}` with a reason of 1 to 1000 characters, and refuses
  one without it `400` (`body-invalid`). The incident report lists each
  cleared collision with the operator who cleared it and the reason, and
  numbers each incident with its `sequence` among the incidents the
  replica emitted. `POST /admin/incidents/{sequence}/clear` clears the
  `ehr_id` a kept incident is about, so the operator console names it
  without its `ehr_id` (#2477).
