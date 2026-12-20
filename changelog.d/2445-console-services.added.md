- The console's Services page lists each service the gateway asks besides
  its nodes, with what it does, its state as the replica last observed it
  and the fault the gateway names beside one that is not up, and a
  service's page shows its state, its fault in words and the replica that
  observed it, read from `GET {base}/operator/dependencies`. A refused or
  unreadable report is drawn as the failure it is (#2445).
