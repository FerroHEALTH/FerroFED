- An `ORDER BY` on a date or a time over several members places every value at
  its instant and a partial date at its first moment. `[[node]] time_zone` in
  the registry declares the zone of a member's times without an offset. Where
  it is not declared and the order or the `LIMIT` depends on it,
  `meta.federation.order` says so, and an answer that may miss a row is not
  `complete`. `MIN` and `MAX` recombine partial dates and answer the stored
  value. Before, every time without an offset sorted after every time with
  one, so a `LIMIT` could cut newer results off in silence (#2582).
