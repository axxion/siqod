# Task 06: Deterministic Build Order

Read a dependency graph from standard input. Each non-empty line is either:
- `NODE <name>` declaring a build target
- `DEP <target> <prerequisite>` stating that `<prerequisite>` must be built before `<target>` (implicitly declares both nodes if not already declared; duplicate edges are ignored)

Compute the lexicographically smallest valid topological ordering of all declared nodes: at every step, among all unbuilt nodes whose prerequisites have all been built, choose the one with the smallest ASCII name.

If a valid ordering exists, print all node names separated by single spaces on one line.
If a cycle prevents building all nodes, print `CYCLE`.
If there are no nodes, print `EMPTY`.
