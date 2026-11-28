- With `[eehrxf.terminology] designations` set, each MyHealth@EU coding a
  laboratory, discharge, imaging or vaccination report gains through the
  terminology server carries the server's designation in that language, as
  a patient summary's codings already did. A server that refuses the
  `$lookup` fails the report, so no designation is left out silently.
