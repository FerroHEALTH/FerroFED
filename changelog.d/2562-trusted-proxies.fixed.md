- Behind a proxy that ends TLS, a refused form in the operator console goes
  back to its own page over `https` (#2562). Name the proxy in the console's
  new `[server] trusted_proxies`. It is empty by default, and a forwarded
  header from any other address is ignored.
