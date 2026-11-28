- Under `[eehrxf.terminology] transcode = "myhealth-eu"` each report is
  translated to meet the required bindings of its own MyHealth@EU guide: a
  laboratory report's `Observation.code` and `ServiceRequest.code` to LOINC
  (Laboratory 9.2.0 `eHDSILabCodeWithExceptions`), so a result recorded in
  NPU gains its LOINC code. The discharge, imaging and vaccination reports
  and the patient summary keep the MyHealth@EU Core bindings, the only ones
  their guides set on the elements the shipped mappings write.
