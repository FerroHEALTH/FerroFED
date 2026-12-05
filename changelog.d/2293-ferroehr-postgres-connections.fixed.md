- The quickstart's FerroEHR PostgreSQL allows 320 connections, where it
  allowed PostgreSQL's default of 100. Its four nodes open a pool per
  storage domain each, up to 240 connections together. Under load the
  database refused them with `remaining connection slots are reserved`.
