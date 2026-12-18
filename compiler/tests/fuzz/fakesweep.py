#!/usr/bin/env python3
"""The fake sweep (9.705): every public function of every library module, called inside each replacement of an effect, against the effect oracle.

    python fakesweep.py --siq PATH --work DIR [--jobs 6] [--modules net,tls] [--list] [--keep]

`with net = net.fake([])` (and `fs.memory()`, `time.fixed`, `rand.seeded`, `io.input`) must discharge only what the replacement answers. The generated
programs of `effects.py` put one sink behind a fake; this script goes the other way round and makes the class of the bug, not the one program: for each
module of `compiler/std`, `siq api std.M` lists its public functions; each one whose parameters can all be written as a plain value (`Int`, `Str`, `Bool`,
`Float`, `Bytes`, empty lists, `none`, and the few library values in `MADE`: a connection of the fake's route, an address, `tls.options()`, a duration) and whose declared effects include the effect of a replacement H is wrapped as

    with H = <replacement> { let _r = M.f(args) }

and held to the oracle of `effects.py`: the primitives the interpreter traces when the program runs must be inside the effects `siq check --effects` reports
for `main`. A violation is a function that reaches the system through a primitive the replacement does not answer (9.705: `tls.system_roots` and the real
`net.sys_roots`). Functions that need a value of a library type (methods, generic functions, closures) are counted and left; every program that the checker
refuses is counted by code.
"""
import argparse
import concurrent.futures
import json
import os
import re
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import effects  # noqa: E402

# the replacements: module -> (constructor, the effect names whose functions it replaces)
HANDLERS = {
    'net': ('net.fake([("localhost:443",|_q:Str|->Str{""})])', ['net']),
    'fs': ('fs.memory()', ['fs']),
    'time': ('time.fixed(5)', ['time']),
    'rand': ('rand.seeded(1)', ['rand']),
    'io': ('io.input("")', ['io', 'stdio']),
}
# modules whose functions are not called: the ring-0 and device modules, and the ones that end the process or start programs
SKIP_MODULES = {'x86', 'window', 'audio', 'audio_win', 'gpu', 'vulkan', 'input', 'input_win', 'input_evdev', 'input_mac', 'steam', 'proc', 'ffi', 'shader'}
SKIP_FUNCTIONS = {'exit', 'abort', 'run', 'spawn', 'start', 'exec', 'kill', 'daemonize', 'sleep', 'serve', 'run_forever', 'wait_forever'}
SIMPLE = {'Int': '0', 'Str': '"sweep-x"', 'Bool': 'false', 'Float': '0.0', 'Bytes': 'Bytes.of([])', 'Char': "'a'"}
FN = re.compile(r'^pub fn ([a-z_0-9]+)\((.*?)\)(?:->(.*?))?(!.*)?$')


def split_params(text):
    out, depth, cur = [], 0, ''
    for ch in text:
        if ch in '([{<':
            depth += 1
        elif ch in ')]}>':
            depth -= 1
        if ch == ',' and depth == 0:
            out.append(cur)
            cur = ''
        else:
            cur += ch
    if cur.strip():
        out.append(cur)
    return out


# library values that a few lines make: type -> (lines that make `NAME`, the value); the connection is a route of the fake, so it opens
MADE = {
    'net.Conn': ('let c0=match net.connect("localhost",443){\nok(c)=>c\nerr(_)=>return\n}', 'c0'),
    'net.Addr': ('', 'net.Addr{host:"localhost",port:443}'),
    'tls.Options': ('', 'tls.options()'),
    'time.Duration': ('', 'time.Duration.from_millis(1)'),
}


def value_of(ty):
    """(setup lines, expression) of a value of the type, or None."""
    ty = ty.strip()
    if ty in SIMPLE:
        return '', SIMPLE[ty]
    if ty.startswith('List['):
        return '', '[]'
    if ty.startswith('Opt['):
        return '', 'none'
    if ty in MADE:
        return MADE[ty]
    return None


def functions(siq, module, work):
    """[(name, [argument texts], [effects])] of the module's public functions that can be called with plain values, and how many were left."""
    rc, out, err = effects.run([siq, 'api', 'std.' + module], work, None, 120)
    found, left = [], 0
    for line in out.split('\n'):
        m = FN.match(line.strip()) if line.startswith('pub fn ') else None
        if not m:
            continue
        name, params, _ret, effs = m.group(1), m.group(2), m.group(3), m.group(4) or ''
        if '[' in name or name in SKIP_FUNCTIONS or '<' in params:
            left += 1
            continue
        args, setup = [], []
        for p in split_params(params):
            if ':' not in p:
                args = None
                break
            v = value_of(p.split(':', 1)[1])
            if v is None:
                args = None
                break
            if v[0] and v[0] not in setup:
                setup.append(v[0])
            args.append(v[1])
        if args is None:
            left += 1
            continue
        found.append((name, (setup, args), re.findall(r'!([a-z]+(?::[a-z]+)?)', effs)))
    return found, left


def one(job):
    siq, work, module, name, (setup, args), handler = job
    d = os.path.join(work, 'w-%s-%s-%s' % (module, name, handler))
    os.makedirs(d, exist_ok=True)
    path = os.path.join(d, 'prog.sq')
    uses = sorted({'use std.' + module, 'use std.' + handler})
    uses = sorted(set(uses) | ({'use std.net'} if any('net.' in x for x in setup + args) else set()) | ({'use std.tls'} if any('tls.' in x for x in setup + args) else set()))
    text = '%s\nfn main(){\nwith %s=%s{\n%s\nlet _r=%s.%s(%s)\n}\n}\n' % ('\n'.join(uses), handler, HANDLERS[handler][0], '\n'.join(setup), module, name, ', '.join(args))
    open(path, 'w', encoding='utf-8', newline='\n').write(text)
    status, detail, result = effects.check_program_union(siq, path, d, 'sweep')
    return module, name, handler, status, detail, text, result, d


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--siq', default=os.environ.get('SIQ', 'siq'))
    ap.add_argument('--work', required=True)
    ap.add_argument('--jobs', type=int, default=6)
    ap.add_argument('--modules', default='')
    ap.add_argument('--list', action='store_true')
    ap.add_argument('--keep', action='store_true')
    a = ap.parse_args()
    siq = os.path.abspath(a.siq)
    work = os.path.abspath(a.work)
    os.makedirs(work, exist_ok=True)
    std = os.path.join(effects.STD)
    mods = [f[:-3] for f in sorted(os.listdir(std)) if f.endswith('.sq')]
    if a.modules:
        mods = [m for m in mods if m in a.modules.split(',')]
    jobs, left_all, count = [], 0, 0
    for m in mods:
        if m in SKIP_MODULES:
            continue
        found, left = functions(siq, m, work)
        left_all += left
        count += len(found)
        for name, args, effs in found:
            for h, (_ctor, names) in HANDLERS.items():
                if any(e in names for e in effs):
                    jobs.append((siq, work, m, name, args, h))
    print('%d functions callable with plain values, %d left (methods, generics, library values); %d programs' % (count, left_all, len(jobs)), flush=True)
    if a.list:
        for j in jobs:
            print('%s.%s under %s' % (j[2], j[3], j[5]))
        return 0
    stats, refused, bad = {'ok': 0, 'refused': 0, 'violation': 0}, {}, []
    with concurrent.futures.ThreadPoolExecutor(a.jobs) as ex:
        for module, name, handler, status, detail, text, result, d in ex.map(one, jobs):
            stats[status] += 1
            if status == 'refused':
                refused[detail] = refused.get(detail, 0) + 1
                print('refused %s.%s under %s: %s' % (module, name, handler, detail), flush=True)
            if status == 'violation':
                bad.append((module, name, handler, detail))
                print('VIOLATION %s.%s under %s: %s' % (module, name, handler, json.dumps(detail)), flush=True)
                open(os.path.join(work, 'violation-%s-%s-%s.sq' % (module, name, handler)), 'w', encoding='utf-8', newline='\n').write(text)
            if not a.keep and status != 'violation':
                shutil.rmtree(d, ignore_errors=True)
    print('sweep: %s; refused per code: %s' % (json.dumps(stats), json.dumps(refused, sort_keys=True)))
    return 1 if bad else 0


if __name__ == '__main__':
    sys.exit(main())
