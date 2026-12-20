- The operator console has a Settings page, linked from the sidebar's foot:
  every deployment-wide setting of the gateway's running configuration by
  section, each with the value it runs, where that value comes from and
  whether a change waits for the next start. Under `config.ui = "managed"`
  an operator changes the editable ones and saves them with a reason as a
  revision on the newest one; a list, a table or a secret is read-only
  there, and a secret shows only whether it is set and the file it is read
  from. The Consent page's settings card links to the page's consent
  section (#2451).
