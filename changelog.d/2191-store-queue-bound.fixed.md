- A call to FerroFED's own PostgreSQL store waits at most one `[store] timeout`
  for a connection, and never runs once its caller has stopped waiting, so a
  request answered with a timeout writes nothing afterwards. The queue of
  calls is bounded at 64 per connection: a call past it is refused at once as
  busy, and a blocking call waits no longer than its queue, a reconnect and
  its statement allow.
