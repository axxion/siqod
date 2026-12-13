# matrix_lib

A dense matrix library over `Buf[Float]` (row-major): `zeros`, `from_rows`, `identity`, `add`, `multiply`, `multiply_blocked`, `transpose`, and `solve` (Gaussian elimination with partial pivoting).
Shape rules are `requires` clauses on the public functions (`a.cols == b.rows`, `a.rows == a.cols`, `vals.len() == rows * cols`); a violation is a contract trap.
Run `siq run` for the hand-worked 2×2 product and a 3×3 solve; `siq test` for the tests; `siq bench src/main.sq` for the two multiply benchmarks (48×48 naive, 96×96 blocked).
Tests cover hand-worked products, identity/transpose, 2×2 and 3×3 systems, a pivot-required system, a singular matrix, a multiply-back check, a property that every block size matches the naive product, and seeded matrices.
