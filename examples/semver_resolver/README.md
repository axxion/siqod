# semver_resolver

Semantic-version requirements (`1.2.3`, `=`, `>=`, `<`, `<=`, `^`, `~`, `1.2.*`, `*`, space/comma AND, `||` OR) over a package index, and a deterministic resolver.
Versions are full SemVer 2.0, including pre-release identifiers (`1.2.3-alpha.1`) and build metadata (parsed and dropped for precedence). A range matches a pre-release only when it names a pre-release at the same major.minor.patch (the npm rule).
The resolver visits package names in sorted order and versions ascending (pre-releases before their release), keeps the first complete solution, and backtracks on a dead end.
Run `siq run` for the demo index (`app ^1.0.0` → `app=1.0.0,http=1.0.0,log=1.0.0,web=1.0.0`).
Tests cover requirement syntax, minimal selection, raising a package and its dependencies, backtracking to a higher `app`, conflicts, unknown packages, circular deps, root-order independence, SemVer 2.0 pre-release precedence, pre-release range matching, invalid pre-releases, a pre-release selection, a determinism property, and seeded root orders.
