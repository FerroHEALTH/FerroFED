- A configuration reload no longer compiles the `[fhir]` face it keeps from
  the start: while `[fhir]` and `[eehrxf.terminology]` are unchanged it keeps
  the running face, so a template or package file of the face that is gone
  no longer refuses a reload that changes only the registry. A managed
  reload, a revision apply and a revision follow resolve each configuration
  once.
