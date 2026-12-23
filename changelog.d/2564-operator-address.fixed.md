- The access record of a call the operator console makes can name the
  operator's address, where it always named the console's (#2564). The console
  passes the address on in `X-Forwarded-For`. List the console in the
  gateway's `[server] trusted_proxies`, with
  `forwarded_header = "x-forwarded-for"`, for the gateway to believe it.
