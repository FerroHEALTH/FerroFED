- The quickstart's FerroPIX sends its audit records to a development sink,
  `ferropix-audit`, where it kept them in its spool with no repository to
  take them. After about 30 000 audited requests the spool was full, FerroPIX
  refused every request with `503`, and the gateway answered every patient
  query `424`.
