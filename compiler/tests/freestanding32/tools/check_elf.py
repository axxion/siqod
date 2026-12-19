"""Checks that the soft F32 helpers in an image built by `siq build --target freestanding-riscv32` are, word for word, the assembly of `f32src.py` (so the
vectors of `check_helpers.py` and the emitter of `rv32.sq` talk about the same code):

    python -I check_elf.py IMAGE            (the image of a program that uses every operation, e.g. `f32.sq`)
"""
import sys, struct
sys.path.insert(0, '.')
import rvasm, f32src


def symbols(path):
    b = open(path, 'rb').read()
    shoff, shnum = struct.unpack_from('<I', b, 32)[0], struct.unpack_from('<H', b, 48)[0]
    secs = [struct.unpack_from('<IIIIIIIIII', b, shoff + 40 * i) for i in range(shnum)]
    sym = [s for s in secs if s[1] == 2][0]
    strt = secs[sym[6]]
    out = {}
    for k in range(sym[5] // 16):
        n, v, sz, info, oth, shn = struct.unpack_from('<IIIBBH', b, sym[4] + 16 * k)
        out[b[strt[4] + n: b.index(b'\0', strt[4] + n)].decode()] = (v, sz)
    return b, out, secs[1]


b, syms, text = symbols(sys.argv[1])
start = syms['__f32add'][0]
end = syms['__f32pack'][0] + syms['__f32pack'][1]
elf_words = [struct.unpack_from('<I', b, text[4] + (a - text[3]))[0] for a in range(start, end, 4)]
by_name = {h[0]: h for h in f32src.HELPERS}
items = []
for n in ['add', 'mul', 'div', 'sqrt', 'cmp', 'f2i', 'i2f', 'pack']:
    items += rvasm.parse(by_name[n][1])
words, _ = rvasm.assemble(items)
print(len(words), len(elf_words), 'IDENTICAL' if words == elf_words else 'DIFFERENT')
sys.exit(0 if words == elf_words else 1)
