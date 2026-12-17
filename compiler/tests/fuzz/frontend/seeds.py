"""The programs the black-box fuzzer (`compiler/tests/fuzz.rs`) starts from, its dictionary, and a port of its `mutate`.

`program_seeds()` is `fuzz.rs`'s `program_seeds()` (the small programs of `examples` and of the test directories, under 6,000 bytes)
plus the inputs of earlier findings in `fuzz/corpus/compiler/`. Both the coverage-guided blocks (`run.py`) and the black-box port
(`blackbox.py`) start from these files, so a comparison of the two differs in the way inputs are made and kept, not in where they start.
"""
import os
import random

HERE = os.path.dirname(os.path.abspath(__file__))
COMPILER = os.path.abspath(os.path.join(HERE, '..', '..', '..'))      # compiler/
SQ_DICT = ["fn ", "let ", "var ", "match ", "if ", "else ", "for ", "in ", "while ", "loop ", "return ", "break", "continue", "struct ", "enum ",
           "impl ", "trait ", "use std.", "@derive(", "comptime ", "unsafe {", "extern \"c\" {", "->", "=>", "..", "..=", "|x|", "{", "}", "(", ")",
           "[", "]", "\"{", "'", "//", "///", "\n", "_", "asm(\""]
INTERESTING = [0, 1, 0x7f, 0x80, 0xff, ord('"'), ord('\\'), ord('{'), ord('}'), ord('['), ord(']'), ord('('), ord(')'), ord('\n')]


def program_seeds():
    files = []
    for d in ['../examples', 'tests/lib', 'tests/heap', 'tests/opt', 'tests/opt_traps', 'tests/comptime']:
        p = os.path.join(COMPILER, d)
        if os.path.isdir(p):
            files += sorted(os.path.join(p, f) for f in os.listdir(p) if f.endswith('.sq'))
    seeds = [open(f, 'rb').read() for f in files]
    seeds = sorted(s for s in seeds if len(s) < 6000)
    corpus = os.path.join(COMPILER, 'tests', 'fuzz', 'corpus', 'compiler')
    if os.path.isdir(corpus):
        seeds += [open(os.path.join(corpus, f), 'rb').read() for f in sorted(os.listdir(corpus))]
    return seeds


def mutate(rng, seed, pool, dict_=SQ_DICT):
    """`fuzz.rs`'s `mutate`: 1 to 4 random changes (bit flip, byte, inserted range, removed range, repeated range, dictionary token, cut,
    splice with another seed, a range repeated up to 300 times, an interesting byte)."""
    v = bytearray(seed)
    for _ in range(1 + rng.randrange(4)):
        n = len(v)
        k = rng.randrange(11)
        if k == 0 and n:
            v[rng.randrange(n)] ^= 1 << rng.randrange(8)
        elif k == 1 and n:
            v[rng.randrange(n)] = rng.choice(INTERESTING) if rng.random() < 0.5 else rng.randrange(256)
        elif k == 2:
            at = rng.randrange(n + 1)
            for _ in range(1 + rng.randrange(8)):
                v.insert(at, rng.randrange(256))
        elif k == 3 and n:
            a = rng.randrange(n)
            del v[a:min(a + 1 + rng.randrange(16), n)]
        elif k == 4 and n:
            a = rng.randrange(n)
            piece = v[a:min(a + 1 + rng.randrange(32), n)]
            at = rng.randrange(n + 1)
            v[at:at] = piece
        elif k in (5, 6) and dict_:
            tok = rng.choice(dict_).encode()
            at = rng.randrange(n + 1)
            if rng.random() < 1 / 3 and n:
                v[at:min(at + len(tok), n)] = tok
            else:
                v[at:at] = tok
        elif k == 7 and n:
            del v[rng.randrange(n):]
        elif k == 8 and pool:
            other = rng.choice(pool)
            a = rng.randrange(n + 1)
            b = rng.randrange(len(other) + 1)
            del v[a:]
            v += other[b:]
        elif k == 9 and n:
            a = rng.randrange(n)
            b = min(a + 1 + rng.randrange(6), n)
            piece = bytes(v[a:b])
            v = bytearray(bytes(v[:a]) + piece * (2 + rng.randrange(300)) + bytes(v[b:]))
        else:
            v.insert(rng.randrange(n + 1), rng.choice(INTERESTING))
        del v[1 << 16:]
    return bytes(v)
