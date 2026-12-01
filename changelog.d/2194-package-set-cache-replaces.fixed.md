- A validator package set read again over changed package files replaces
  the one read before from the same paths, so the process holds at most one
  per path list and a reload over a replaced package frees the old set.
