# Task 10: Hierarchical Permission Evaluator

Read access-control commands from standard input, one per non-empty line:
- `ROLE <name> <perms>`: grant comma-separated permissions to `<name>` (each permission is one of `read`, `write`, `exec`, `admin`, or `-` for none). Multiple `ROLE` commands for the same name add to its direct grants.
- `INHERIT <child> <parent>`: `<child>` inherits all effective permissions of `<parent>` (transitively; inheritance graph is acyclic).
- `REVOKE <role> <perm>`: explicitly deny `<perm>` on `<role>`.
- `CHECK <role> <perm>`: evaluate whether `<role>` currently has `<perm>` and print `YES` or `NO`.

Effective permissions of a role `R` are:
1. The union of `R`'s direct grants and the effective permissions of every parent `P` of `R`,
2. MINUS any permission explicitly `REVOKE`d on `R`.

A permission revoked on a role is not among that role's effective permissions, so its children do not receive it from that role. A child still has it if the child is granted it directly or receives it from another parent, unless it is also revoked on the child. A `ROLE` grant after a `REVOKE` on the same role does NOT clear the `REVOKE`; a revocation always takes precedence on its own role.

Process commands in order: a `CHECK` uses the grants, revocations and inheritance given on the lines before it. Only `CHECK` produces output.
