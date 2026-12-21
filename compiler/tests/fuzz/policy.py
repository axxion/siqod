"""Generation policies for the differential fuzz generator (item 9.311).

Controlled by the environment variable `SIQ_FUZZ_POLICY`:
- unset / empty / `off` / `default`: disabled (`load(seed)` returns `None`), preserving
  byte-for-byte identical output for all existing seeds.
- comma-separated policy names, or `all` for every policy:
  - `opctx`: operator contexts per sub-tree (additive, bitwise, bitshift, multiplicative,
    addmul, logical, identities, mixed) so clusters like `(x | c1) ^ (x | c2)` occur.
  - `constbuf`: per-type constant buffer reusing earlier constants, their negations,
    bitwise complements, +/-1 neighbors, and random runs of 1s and 0s.
  - `consttree`: all-constant and half-constant expression sub-trees (feeds constant
    folding, branch folding, and pure call folding).
  - `subexpr`: per-type buffer of recently bound pure sub-expressions reused in later
    expressions (feeds CSE, self-operand identities, and params).
  - `resample`: per-seed probability resampling (depth 1..4, leaf/stop/context/buffer
    probabilities, plus targeted statements for match/switch and sum-loop shapes).

Every policy uses its own deterministic `random.Random` stream seeded from `(seed, spec)`
so it never disturbs the base generator when disabled and stays reproducible per seed.
"""
import os
import random

ALL_POLICIES = ("opctx", "constbuf", "consttree", "subexpr", "resample")

# Operator contexts for `iexp`: each restricts the operator pool inside a sub-tree so
# related instructions cluster together and expose algebraic / bitwise / shift rules.
OP_CONTEXTS = {
    "additive": ["wadd", "wsub", "rawadd", "rawsub", "neg", "cmpint"],
    "bitwise": ["and", "or", "xor", "not"],
    "bitshift": ["and", "or", "xor", "not", "shl", "shr", "rot", "swap", "rev", "pc"],
    "multiplicative": ["wmul", "rawmul", "div", "mod", "divlit", "modlit", "rawpow"],
    "addmul": ["wadd", "wsub", "wmul", "rawadd", "rawsub", "rawmul", "divlit", "modlit"],
    "logical": ["cond", "cmpint", "and", "or", "xor", "not"],
    "identities": ["and", "or", "xor", "not", "shl", "shr", "rawadd", "rawsub", "rawmul", "divlit", "modlit", "cmpint"],
    "mixed": None,
}
OP_CONTEXT_NAMES = tuple(OP_CONTEXTS.keys())

# Safe operators for all-constant sub-trees that lower to foldable SIR `IBin`/`IUn`/`conv`.
CONST_TREE_OPS = ["rawadd", "rawsub", "rawmul", "and", "or", "xor", "not", "shl", "shr", "divlit", "modlit", "conv", "neg", "cmpint", "cond"]


def parse_spec(raw=None):
    """Parse `SIQ_FUZZ_POLICY` into a canonical frozenset of enabled policy names."""
    if raw is None:
        raw = os.environ.get("SIQ_FUZZ_POLICY", "")
    raw = raw.strip().lower()
    if not raw or raw in ("0", "off", "none", "default"):
        return frozenset()
    out = set()
    for part in raw.split(","):
        p = part.strip()
        if not p:
            continue
        if p in ("1", "all", "on"):
            out.update(ALL_POLICIES)
        elif p in ALL_POLICIES:
            out.add(p)
        else:
            raise ValueError(f"unknown SIQ_FUZZ_POLICY `{p}`; expected {', '.join(ALL_POLICIES)}, all, or off")
    return frozenset(out)


class Policy:
    def __init__(self, seed, enabled):
        self.seed = seed
        self.enabled = enabled
        spec = ",".join(sorted(enabled))
        self.r = random.Random(f"policy:{seed}:{spec}")

        self.opctx = "opctx" in enabled
        self.constbuf = "constbuf" in enabled
        self.consttree = "consttree" in enabled
        self.subexpr = "subexpr" in enabled
        self.resample = "resample" in enabled

        # Per-seed resampled probabilities (when `resample` is off, use moderate fixed values).
        if self.resample:
            self.p_leaf_var = self.r.uniform(0.30, 0.80)
            self.p_early_stop = self.r.uniform(0.03, 0.20)
            self.expr_depth = self.r.choice([2, 2, 3, 3, 4, 4])
            self.p_opctx = self.r.uniform(0.60, 0.95)
            self.p_keep_ctx = self.r.uniform(0.70, 0.95)
            self.p_buf_reuse = self.r.uniform(0.30, 0.65)
            self.p_bitrun = self.r.uniform(0.20, 0.40)
            self.p_allconst = self.r.uniform(0.22, 0.48)
            self.p_halfconst = self.r.uniform(0.15, 0.35)
            self.p_subexpr = self.r.uniform(0.25, 0.50)
            self.p_self_op = self.r.uniform(0.15, 0.35)
            self.p_extra_stmt = self.r.uniform(0.25, 0.55)
            self.extra_stmts = self.r.choice([1, 2, 3, 4])
            # Per-seed weights over operator contexts
            self.ctx_weights = [self.r.uniform(0.2, 3.0) for _ in OP_CONTEXT_NAMES]
        else:
            self.p_leaf_var = 0.70
            self.p_early_stop = 0.15
            self.expr_depth = 2
            self.p_opctx = 0.75
            self.p_keep_ctx = 0.85
            self.p_buf_reuse = 0.40
            self.p_bitrun = 0.25
            self.p_allconst = 0.25
            self.p_halfconst = 0.25
            self.p_subexpr = 0.30
            self.p_self_op = 0.18
            self.p_extra_stmt = 0.30
            self.extra_stmts = 0
            self.ctx_weights = [1.0] * len(OP_CONTEXT_NAMES)

        # Runtime state during generation of one program.
        self.const_buf = {}       # type -> list[int] (ring buffer up to 16)
        self.expr_buf = {}        # type -> list[str] (recently emitted variable names / pure subexprs)
        self.active_ctx = None    # current operator context name or None
        self.const_mode = None    # None | 'all' | 'half'
        self._in_root = False

    def depth_for(self, base_d):
        if not self.resample:
            return base_d
        # Scale gently relative to caller's requested depth while staying within 1..4.
        return max(1, min(4, self.expr_depth if base_d >= 2 else base_d))

    # ---- constant buffer & bit runs ------------------------------------------------------------------------------
    def record_const(self, t, v):
        buf = self.const_buf.setdefault(t, [])
        if len(buf) >= 16:
            buf.pop(0)
        buf.append(v)

    def bitrun_value(self, bits, is_signed, lo, hi):
        """A random run of 1s or 0s of random length at a random bit position, clamped to [lo, hi]."""
        r = self.r
        # Keep signed values well-typed and include small powers of two / all-ones / alternating runs.
        kind = r.randrange(4)
        if kind == 0:
            # Run of 1s of length `ln` shifted by `sh`
            ln = r.randrange(1, bits)
            sh = r.randrange(0, max(1, bits - ln))
            v = ((1 << ln) - 1) << sh
        elif kind == 1:
            # Run of 0s inside all-ones mask
            mask = (1 << bits) - 1
            ln = r.randrange(1, bits)
            sh = r.randrange(0, max(1, bits - ln))
            v = mask ^ (((1 << ln) - 1) << sh)
        elif kind == 2:
            # Small powers of two and neighbors (feeds rem_test, shifts, mul/div identities)
            v = r.choice([0, 1, 2, 4, 8, 16, 32, 64, 128, 256, -1 if is_signed else 3])
        else:
            # Complement of a single bit
            mask = (1 << bits) - 1
            v = mask ^ (1 << r.randrange(0, bits))
        if is_signed:
            sign_bit = 1 << (bits - 1)
            v &= (1 << bits) - 1
            if v >= sign_bit:
                v -= 1 << bits
        return max(lo, min(hi, v))

    def draw_int_value(self, t, bits, is_signed, lo, hi, fallback_fn):
        """Draw an integer constant using `constbuf` (reuse/neg/complement/bit-runs) or fallback."""
        if not self.constbuf:
            return fallback_fn(t)
        r = self.r
        buf = self.const_buf.get(t)
        if buf and r.random() < self.p_buf_reuse:
            base = r.choice(buf)
            xform = r.randrange(5)
            if xform == 0:
                v = base
            elif xform == 1:
                v = -base if is_signed else ((1 << bits) - base) & ((1 << bits) - 1)
            elif xform == 2:
                # Bitwise complement
                v = (-base - 1) if is_signed else (((1 << bits) - 1) ^ (base & ((1 << bits) - 1)))
            elif xform == 3:
                v = base + 1
            else:
                v = base - 1
            v = max(lo, min(hi, v))
            self.record_const(t, v)
            return v
        if r.random() < self.p_bitrun:
            v = self.bitrun_value(bits, is_signed, lo, hi)
            self.record_const(t, v)
            return v
        v = fallback_fn(t)
        self.record_const(t, v)
        return v

    # ---- sub-tree context & constant-tree mode -------------------------------------------------------------------
    def enter_iexp(self):
        """Returns a saved state token to pass to `leave_iexp`."""
        saved = (self._in_root, self.active_ctx, self.const_mode)
        if not self._in_root:
            self._in_root = True
            if self.opctx and self.r.random() < self.p_opctx:
                self.active_ctx = self.r.choices(OP_CONTEXT_NAMES, weights=self.ctx_weights, k=1)[0]
            else:
                self.active_ctx = None
            if self.consttree:
                u = self.r.random()
                if u < self.p_allconst:
                    self.const_mode = "all"
                elif u < self.p_allconst + self.p_halfconst:
                    self.const_mode = "half"
                else:
                    self.const_mode = None
        else:
            if self.opctx and self.active_ctx is not None and self.r.random() > self.p_keep_ctx:
                self.active_ctx = self.r.choices(OP_CONTEXT_NAMES, weights=self.ctx_weights, k=1)[0]
        return saved

    def leave_iexp(self, saved):
        self._in_root, self.active_ctx, self.const_mode = saved

    def pick_iexp_op(self, default_ops, pick_fn):
        if self.const_mode == "all":
            return pick_fn(CONST_TREE_OPS)
        if self.opctx and self.active_ctx is not None:
            pool = OP_CONTEXTS[self.active_ctx]
            if pool is not None:
                return pick_fn(pool)
        return pick_fn(default_ops)

    def want_const_leaf(self):
        """Return True if leaf should be a literal, False if variable, None for default 0.7 var chance."""
        if self.const_mode == "all":
            return True
        if self.const_mode == "half":
            return self.r.random() < 0.5
        if self.resample:
            return self.r.random() >= self.p_leaf_var
        return None

    # ---- sub-expression reuse buffer -----------------------------------------------------------------------------
    def record_subexpr(self, t, expr):
        if not self.subexpr:
            return
        buf = self.expr_buf.setdefault(t, [])
        if expr not in buf:
            if len(buf) >= 12:
                buf.pop(0)
            buf.append(expr)

    def reuse_subexpr(self, t, valid_vars):
        """Return a previously recorded variable/sub-expression still in scope, or None."""
        if not self.subexpr or self.const_mode == "all":
            return None
        buf = self.expr_buf.get(t)
        if not buf or self.r.random() >= self.p_subexpr:
            return None
        vset = set(valid_vars)
        live = [e for e in buf if e in vset]
        if not live:
            return None
        return self.r.choice(live)

    def clear_subexprs(self):
        self.expr_buf.clear()


def load(seed):
    enabled = parse_spec()
    return Policy(seed, enabled) if enabled else None
