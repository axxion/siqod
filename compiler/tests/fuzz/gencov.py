#!/usr/bin/env python3
"""Grammar coverage of the generator (9.64): which (parent kind, child kind) pairs the programs of a range of seeds contain.

    python gencov.py FIRST COUNT [--all] [--json]     (SIQ_FUZZ_SWARM=0: the fixed distribution, without the swarm profiles of swarm.py)

A *node* is a call of an expression or statement method of the generator (`iexp`, `fexp`, `sexp`, `bexp`, `cmp`, `stmt`,
`expr_of`) or of one of the feature blocks (`b_list`, `b_enum`, ...); its *kind* is the first alternative its method picked
(`iexp:wadd`, `stmt:for`, `sexp:slice`). A pair is a node and the node made inside it. Printed: how many pairs were produced and
how often the most frequent ones, and the pairs that were never produced although they are possible in the grammar: for
every kind of a method, each method that this same method calls for some other kind (`iexp:wadd` calls `iexp`, so
`iexp:cond` calling `iexp` is expected; `sexp:slice` never calling `bexp` is not listed because `sexp` calls `bexp` only
for another kind: it is). The list is what a generator change should aim at, not a bug.
"""
import collections
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import blocks  # noqa: E402
import gen as G  # noqa: E402

METHODS = ['iexp', 'fexp', 'sexp', 'bexp', 'cmp', 'stmt', 'expr_of', 'conv_int', 'conv_float_int', 'tmpvar']


class Cov:
    def __init__(self):
        self.stack = []
        self.pairs = collections.Counter()           # (parent label, child label)
        self.by_method = collections.Counter()       # (parent label, child method)
        self.kinds = collections.defaultdict(set)    # method -> kinds seen
        self.calls = collections.defaultdict(set)    # method -> child methods it ever called
        self.nodes = collections.Counter()

    def label(self, fr):
        return f"{fr['m']}:{fr['kind'] or '-'}"

    def enter(self, name):
        fr = {'m': name, 'kind': None}
        self.stack.append(fr)
        return fr

    def leave(self, fr):
        self.stack.pop()
        self.kinds[fr['m']].add(fr['kind'] or '-')
        self.nodes[self.label(fr)] += 1
        if self.stack:
            par = self.stack[-1]
            self.pairs[(self.label(par), self.label(fr))] += 1
            self.by_method[(self.label(par), fr['m'])] += 1
            self.calls[par['m']].add(fr['m'])


def install(cov):
    def wrap(cls, name):
        orig = getattr(cls, name, None)
        if orig is None:
            return

        def f(self, *a, **k):
            fr = cov.enter(name)
            try:
                return orig(self, *a, **k)
            finally:
                cov.leave(fr)
        f.__name__ = name
        setattr(cls, name, f)
    for n in METHODS:
        wrap(blocks.Prog, n)
    orig_pick = G.Gen.pick

    def pick(self, xs):
        v = orig_pick(self, xs)
        if cov.stack and cov.stack[-1]['kind'] is None and isinstance(v, str) and re.fullmatch(r'[a-z_]+', v):
            cov.stack[-1]['kind'] = v
        return v
    G.Gen.pick = pick
    # the blocks: each is a node of kind `block`
    for i, b in enumerate(blocks.BLOCKS):
        def mk(b):
            def f(g):
                fr = cov.enter(b.__name__)
                fr['kind'] = 'block'
                try:
                    return b(g)
                finally:
                    cov.leave(fr)
            f.__name__ = b.__name__
            return f
        blocks.BLOCKS[i] = mk(b)


def report(cov, show_all=False):
    out = []
    out.append(f"nodes {sum(cov.nodes.values())}, kinds {len(cov.nodes)}, pairs produced {len(cov.pairs)} "
               f"({sum(cov.pairs.values())} in all)")
    out.append("pairs produced fewer than 10 times: %d, fewer than 100 times: %d (SIQ_FUZZ_SWARM=%s)" % (
        sum(1 for n in cov.pairs.values() if n < 10), sum(1 for n in cov.pairs.values() if n < 100), os.environ.get('SIQ_FUZZ_SWARM', '1')))
    out.append("most frequent pairs:")
    for (p, c), n in cov.pairs.most_common(12):
        out.append(f"  {n:7d}  {p} -> {c}")
    never = []
    for m, kinds in sorted(cov.kinds.items()):
        for k in sorted(kinds):
            lab = f"{m}:{k}"
            if k == '-' or cov.nodes[lab] < 3:   # a leaf, or too rare to say that a pair is missing
                continue
            for cm in sorted(cov.calls[m]):
                if (lab, cm) not in cov.by_method:
                    never.append((lab, cm))
    out.append(f"pairs never produced (a kind seen 3 times or more that never made a node of a method that its method makes for other kinds): {len(never)}")
    for lab, cm in (never if show_all else never[:40]):
        out.append(f"  {lab} -> {cm}")
    if not show_all and len(never) > 40:
        out.append(f"  ... {len(never) - 40} more (--all)")
    return out, never


def main(argv):
    show_all = '--all' in argv
    args = [a for a in argv if not a.startswith('--')]
    first = int(args[0]) if args else 1
    count = int(args[1]) if len(args) > 1 else 100
    cov = Cov()
    install(cov)
    for s in range(first, first + count):
        blocks.build_program(s)
    out, never = report(cov, show_all)
    print('\n'.join(out))
    if '--json' in argv:
        import json
        print(json.dumps({'pairs': {f"{p} -> {c}": n for (p, c), n in cov.pairs.items()}, 'never': [f"{a} -> {b}" for a, b in never]}))


if __name__ == '__main__':
    main(sys.argv[1:])
