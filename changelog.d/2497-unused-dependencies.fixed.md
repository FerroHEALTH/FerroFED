- The release binary builds again: the server no longer lists `jsonwebtoken`,
  which only its tests use, as a dependency, and pull request CI lints each
  package's shipped targets with warnings denied, as the release builds them (#2497).
