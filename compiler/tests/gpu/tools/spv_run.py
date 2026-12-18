"""A small interpreter for the SPIR-V modules that `siq shader` writes for a fragment stage (5.9g2d): it runs one invocation, with numpy `float32`, and gives the
colours the module writes (or that it killed the invocation). It is not `spirv-val` and not a driver: it is a second reading of the module, by a program that
shares nothing with the compiler, so that what the compiler lowers (loops, `match`, early `return`, dynamic indexes, `discard`) can be compared with what the
software device computes. It knows only the instructions the writer uses (no images, no samplers): a module with one is refused.
"""
import struct
import numpy as np

F = np.float32

OPS = {
    'Name': 5, 'ExtInstImport': 11, 'ExtInst': 12, 'MemModel': 14, 'EntryPoint': 15, 'ExecMode': 16, 'Cap': 17, 'TVoid': 19, 'TBool': 20, 'TInt': 21, 'TFloat': 22,
    'TVec': 23, 'TRArr': 29, 'TStruct': 30, 'TPtr': 32, 'TFn': 33, 'CTrue': 41, 'CFalse': 42, 'Const': 43, 'Function': 54, 'FnEnd': 56, 'Var': 59, 'Load': 61,
    'Store': 62, 'AccessChain': 65, 'Decorate': 71, 'MemberDec': 72, 'CompConstruct': 80, 'CompExtract': 81, 'FToS': 110, 'SToF': 111, 'Bitcast': 124, 'SNeg': 126,
    'FNeg': 127, 'IAdd': 128, 'FAdd': 129, 'ISub': 130, 'FSub': 131, 'IMul': 132, 'FMul': 133, 'SDiv': 135, 'FDiv': 136, 'SRem': 138, 'LogEq': 164, 'LogNe': 165,
    'LogOr': 166, 'LogAnd': 167, 'LogNot': 168, 'Select': 169, 'IEq': 170, 'INe': 171, 'SGt': 173, 'SGe': 175, 'SLt': 177, 'SLe': 179, 'FOEq': 180, 'FUNe': 183,
    'FOLt': 184, 'FOGt': 186, 'FOLe': 188, 'FOGe': 190, 'Phi': 245, 'LoopMerge': 246, 'SelMerge': 247, 'Label': 248, 'Branch': 249, 'BranchCond': 250,
    'Kill': 252, 'Return': 253,
}
NAME = {v: k for k, v in OPS.items()}


def words_of(data):
    return struct.unpack('<%dI' % (len(data) // 4), data)


def parse(ws):
    """The instructions of a module after the header: (opcode, operand words)."""
    out, i = [], 5
    while i < len(ws):
        n, op = ws[i] >> 16, ws[i] & 0xffff
        out.append((op, list(ws[i + 1:i + n])))
        i += n
    return out


def s32(x):
    x &= 0xffffffff
    return x - (1 << 32) if x >= (1 << 31) else x


class Module:
    def __init__(self, data):
        self.ins = parse(words_of(data))
        self.types, self.consts, self.vars = {}, {}, {}
        self.deco = {}
        self.blocks, self.order = {}, []
        self.glsl = None
        cur = None
        for op, w in self.ins:
            if op == OPS['Decorate']:
                self.deco.setdefault(w[0], {})[w[1]] = w[2:]
            elif op in (OPS['TVoid'], OPS['TBool'], OPS['TInt'], OPS['TFloat'], OPS['TVec'], OPS['TPtr'], OPS['TStruct'], OPS['TRArr'], OPS['TFn']):
                self.types[w[0]] = (NAME[op], w[1:])
            elif op == OPS['CTrue']:
                self.consts[w[1]] = True
            elif op == OPS['CFalse']:
                self.consts[w[1]] = False
            elif op == OPS['Const']:
                ty = self.types[w[0]]
                if ty[0] == 'TFloat':
                    self.consts[w[1]] = F(np.array([w[2]], dtype=np.uint32).view(np.float32)[0])
                else:
                    self.consts[w[1]] = s32(w[2])
            elif op == OPS['Var'] and cur is None:
                self.vars[w[1]] = (w[0], w[2])
            elif op == OPS['ExtInstImport']:
                self.glsl = w[0]
            elif op == OPS['Label']:
                cur = w[0]
                self.blocks[cur] = []
                self.order.append(cur)
            elif op == OPS['Function']:
                cur = None
            elif cur is not None:
                self.blocks[cur].append((op, w))
            elif op in (OPS['Cap'], OPS['MemModel'], OPS['EntryPoint'], OPS['ExecMode'], OPS['Name'], OPS['MemberDec'], OPS['FnEnd']):
                pass
            elif op == OPS['Var']:
                pass

    def location(self, v):
        d = self.deco.get(v, {})
        return d[30][0] if 30 in d else None

    def builtin(self, v):
        d = self.deco.get(v, {})
        return d[11][0] if 11 in d else None

    def run(self, frag_coord, buffers, varyings=None, limit=2000000):
        """One invocation: `buffers` maps (set, binding) to a float32 array. Returns (killed, {location: tuple of four float32}); the key 'depth' holds
        the float32 a module wrote to BuiltIn FragDepth."""
        val = dict(self.consts)
        mem = {}  # variable id -> value, for Private/Output
        outs = {}
        killed = False
        label = self.order[0]
        prev = None
        steps = 0
        while True:
            steps += 1
            assert steps < limit, 'the module does not stop'
            phis = []
            body = self.blocks[label]
            nxt = None
            for op, w in body:
                name = NAME.get(op)
                if name == 'Phi':
                    assert prev is not None
                    for k in range(2, len(w), 2):
                        if w[k + 1] == prev:
                            phis.append((w[1], w[k]))
                            break
                    else:
                        raise AssertionError('a phi has no value from block %d' % prev)
                    continue
                if phis:
                    # All the phis of a block read their operands at once.
                    snap = [(r, val[v]) for r, v in phis]
                    for r, x in snap:
                        val[r] = x
                    phis = []
                if name == 'Load':
                    p = val_ptr(self, val, w[2], frag_coord, buffers, varyings or {}, mem)
                    val[w[1]] = p
                elif name == 'Store':
                    tgt = w[0]
                    if tgt in val and isinstance(val[tgt], tuple) and val[tgt][:1] == ('buf',):
                        raise AssertionError('a store to a buffer')
                    if self.builtin(tgt) == 22:
                        # BuiltIn FragDepth: one float.
                        outs['depth'] = F(val[w[1]])
                        continue
                    loc = self.location(tgt)
                    outs[loc] = tuple(F(c) for c in val[w[1]])
                elif name == 'AccessChain':
                    base = w[2]
                    key = (self.deco[base][34][0], self.deco[base][33][0])
                    idx = val[w[4]]
                    val[w[1]] = ('buf', key, idx)
                elif name == 'CompConstruct':
                    val[w[1]] = tuple(val[x] for x in w[2:])
                elif name == 'CompExtract':
                    val[w[1]] = val[w[2]][w[3]]
                elif name in ('FAdd', 'FSub', 'FMul', 'FDiv'):
                    a, b = F(val[w[2]]), F(val[w[3]])
                    with np.errstate(all='ignore'):
                        val[w[1]] = F({'FAdd': a + b, 'FSub': a - b, 'FMul': a * b, 'FDiv': a / b}[name])
                elif name == 'FNeg':
                    val[w[1]] = F(-F(val[w[2]]))
                elif name in ('IAdd', 'ISub', 'IMul'):
                    a, b = val[w[2]], val[w[3]]
                    val[w[1]] = s32({'IAdd': a + b, 'ISub': a - b, 'IMul': a * b}[name])
                elif name == 'SNeg':
                    val[w[1]] = s32(-val[w[2]])
                elif name == 'SDiv':
                    a, b = val[w[2]], val[w[3]]
                    q = abs(a) // abs(b)
                    val[w[1]] = s32(q if (a < 0) == (b < 0) else -q)
                elif name == 'SRem':
                    a, b = val[w[2]], val[w[3]]
                    r = abs(a) % abs(b)
                    val[w[1]] = s32(r if a >= 0 else -r)
                elif name in ('IEq', 'INe', 'SGt', 'SGe', 'SLt', 'SLe', 'FOEq', 'FUNe', 'FOLt', 'FOGt', 'FOLe', 'FOGe'):
                    a, b = val[w[2]], val[w[3]]
                    val[w[1]] = bool({'IEq': a == b, 'INe': a != b, 'SGt': a > b, 'SGe': a >= b, 'SLt': a < b, 'SLe': a <= b, 'FOEq': a == b, 'FUNe': a != b,
                                      'FOLt': a < b, 'FOGt': a > b, 'FOLe': a <= b, 'FOGe': a >= b}[name])
                elif name in ('LogEq', 'LogNe', 'LogOr', 'LogAnd'):
                    a, b = val[w[2]], val[w[3]]
                    val[w[1]] = {'LogEq': a == b, 'LogNe': a != b, 'LogOr': a or b, 'LogAnd': a and b}[name]
                elif name == 'LogNot':
                    val[w[1]] = not val[w[2]]
                elif name == 'Select':
                    val[w[1]] = val[w[3]] if val[w[2]] else val[w[4]]
                elif name == 'FToS':
                    x = float(val[w[2]])
                    val[w[1]] = s32(int(x)) if x == x and abs(x) < 2 ** 31 else 0
                elif name == 'SToF':
                    val[w[1]] = F(val[w[2]])
                elif name == 'Bitcast':
                    val[w[1]] = s32(int(np.array([val[w[2]]], dtype=np.float32).view(np.uint32)[0]))
                elif name == 'ExtInst':
                    a = F(val[w[4]])
                    k = w[3]
                    with np.errstate(all='ignore'):
                        if k == 31:
                            r = np.sqrt(a)
                        elif k == 4:
                            r = np.abs(a)
                        elif k == 37:
                            r = np.minimum(a, F(val[w[5]]))
                        elif k == 40:
                            r = np.maximum(a, F(val[w[5]]))
                        elif k == 8:
                            r = np.floor(a)
                        elif k == 9:
                            r = np.ceil(a)
                        elif k == 3:
                            r = np.trunc(a)
                        elif k == 26:
                            r = np.power(a, F(val[w[5]]))
                        elif k == 29:
                            r = np.exp2(a)
                        elif k == 30:
                            r = np.log2(a)
                        else:
                            raise AssertionError('GLSL.std.450 instruction %d' % k)
                    val[w[1]] = F(r)
                elif name in ('LoopMerge', 'SelMerge'):
                    pass
                elif name == 'Branch':
                    nxt = w[0]
                    break
                elif name == 'BranchCond':
                    nxt = w[1] if val[w[0]] else w[2]
                    break
                elif name == 'Kill':
                    return True, outs
                elif name == 'Return':
                    return False, outs
                else:
                    raise AssertionError('instruction %s (%d) is not one this interpreter knows' % (name, op))
            prev, label = label, nxt
            assert label is not None


def val_ptr(mod, val, ptr, frag_coord, buffers, varyings, mem):
    """The value a Load reads from a pointer id."""
    if ptr in val and isinstance(val[ptr], tuple) and val[ptr][:1] == ('buf',):
        _, key, idx = val[ptr]
        arr = buffers[key]
        return F(arr[idx])
    if ptr in mod.vars:
        b = mod.builtin(ptr)
        if b == 15:
            return tuple(F(c) for c in frag_coord)
        loc = mod.location(ptr)
        if loc is not None and loc in varyings:
            return tuple(F(c) for c in varyings[loc])
        raise AssertionError('an input that this interpreter does not provide: %r' % ptr)
    raise AssertionError('a load from %r' % ptr)
