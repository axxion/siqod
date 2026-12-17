"""Swarm configuration of the generator: per seed, a feature mask and weights (Groce et al., "Swarm testing").

A program of the generator used to draw every construct from one fixed distribution, so a feature that is rare in the
distribution was rare in every program, and two features that mask each other (a block of floats crowds out a block of
strings) always did. A `Profile` is made from the seed alone (its own random stream, the generator's is not touched), so a seed
is still one program on every machine:

* `block_weight(name)`: the weight of a feature block (`b_generic`, `b_tasks`, ..): the product of the weight of its group
  (generics, closures, tasks, `mut` parameters, loops, `match` and enums, `Opt`/`Res`, strings, floats, structs, collections,
  bits) and the weight it had in the fixed list; a group is off for about 40 % of the seeds;
* `kind_weight(alt)`: the weight of a kind named at a `pick` of three or more words (`wadd`, `shl`, `for`, `match`, `strapp`, ..), one
  weight per word for the whole program, so a kind is off (weight 3 %) for about a quarter of the seeds and 1 to 9 times as likely as
  its neighbours for the others;
* `p_float`, `p_f32`, `n_blocks`: the chance of float types and the number of feature blocks.

`SIQ_FUZZ_SWARM=0` gives back the fixed distribution (the programs the seeds made before the swarm); `gencov.py` and `metrics.py` take the same switch.
"""
import os
import random
import re

# group -> the feature blocks that belong to it (blocks of no group stand alone, with a weight of their own)
GROUPS = {
    'generics': ['b_generic', 'b_constgen', 'b_comptime'],
    'closures': ['b_closure', 'b_closure2', 'b_pipe'],
    'tasks': ['b_tasks'],
    'mutparams': ['b_cow', 'b_alias', 'b_own', 'b_calls'],
    'loops': ['b_loops', 'b_unroll', 'b_list'],
    'match': ['b_enum', 'b_enum2'],
    'optres': ['b_optres', 'b_parse'],
    'strings': ['b_str', 'b_laws_str', 'b_chars'],
    'floats': ['b_float', 'b_laws_float', 'b_floatkeys'],
    'structs': ['b_struct', 'b_layout', 'b_pair', 'b_recur'],
    'collections': ['b_coll', 'b_model', 'b_laws_list', 'b_buf', 'b_array'],
    'bits': ['b_bits', 'b_laws_int', 'b_simd', 'b_fixint', 'b_builtins'],
    'lib': ['b_lib', 'b_iter'],
}
OF_BLOCK = {b: g for g, bs in GROUPS.items() for b in bs}
KIND = re.compile(r'[a-z_]+')


def enabled():
    return os.environ.get('SIQ_FUZZ_SWARM', '1') != '0'


class Profile:
    def __init__(self, seed):
        r = random.Random(f"swarm:{seed}")
        self.salt = r.getrandbits(48)
        self.group = {g: (0.0 if r.random() < 0.4 else 1.0 + 4.0 * r.random() ** 2) for g in GROUPS}
        if not any(self.group.values()):
            self.group[r.choice(sorted(GROUPS))] = 2.0
        self.alone = r.random()            # stand-alone blocks (b_arith, b_trap-free ones): on at a weight of their own
        self.off_kinds = r.choice([0.1, 0.25, 0.4])
        self.p_float = r.choice([0.05, 0.7, 0.95])
        self.p_f32 = r.choice([0.0, 0.4, 0.8])
        self.n_blocks = r.choice([1, 2, 3, 3, 4, 4, 5, 6])
        self.shadow = r.choice([0.0, 0.5, 1.0, 3.0])   # the weight of the `shadow` statement
        self._kinds = {}
        self._words = {}

    def kind_weight(self, alt):
        w = self._kinds.get(alt)
        if w is None:
            u = random.Random(f"{self.salt}:{alt}").random()
            w = 0.03 if u < self.off_kinds else 1.0 + 8.0 * ((u - self.off_kinds) / (1.0 - self.off_kinds)) ** 2
            self._kinds[alt] = w
        return w

    def weights_of(self, xs):
        """The weights of a `pick` list of kind words, or None when it is not one (numbers, names, operators, a pair)."""
        key = tuple(xs)
        if key in self._words:
            return self._words[key]
        ws = None
        if len(xs) >= 3 and all(isinstance(x, str) and KIND.fullmatch(x) for x in xs) and not {'true', 'false'} & set(xs):
            ws = [self.shadow if x == 'shadow' else self.kind_weight(x) for x in xs]
        self._words[key] = ws
        return ws

    def block_weight(self, name, base):
        g = OF_BLOCK.get(name)
        w = self.group[g] if g else (0.5 + 2.0 * self.alone)
        return w * base


def profile(seed):
    return Profile(seed) if enabled() else None
