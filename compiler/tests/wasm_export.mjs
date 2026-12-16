// A host that is not a page and has no Siqod library: instantiates a module built with `--target wasm` from `tests/wasm_export/kit.sq`
// with stubs for what it imports from WASI, calls `_start` once, then calls the module's exports as a page would. Prints one JSON line.
//   node wasm_export.mjs kit.wasm
import { readFile } from "node:fs/promises";

const wasi = {
    proc_exit(code) {
        throw new Error("trap " + code);
    },
};
const imports = { wasi_snapshot_preview1: new Proxy(wasi, { get: (t, k) => t[k] ?? (() => 0) }) };
const { instance } = await WebAssembly.instantiate(await readFile(process.argv[2]), imports);
const x = instance.exports;
x._start();
const u8 = () => new Uint8Array(x.memory.buffer);
const put = (s) => {
    const b = typeof s === "string" ? new TextEncoder().encode(s) : s;
    const h = Number(x.siq_alloc(BigInt(b.length)));
    u8().set(b, h + 16);
    return BigInt(h);
};
const raw = (h) => {
    const a = Number(h), n = Number(new DataView(x.memory.buffer).getBigInt64(a + 8, true));
    return u8().slice(a + 16, a + 16 + n);
};
const live = () => new DataView(x.memory.buffer).getBigInt64(8, true);
const out = { exports: WebAssembly.Module.exports(await WebAssembly.compile(await readFile(process.argv[2]))).map((e) => e.name).sort() };
out.version = x.kit_version();
out.add3 = [x.add3(1n, 2n, 3n), x.add3(-5n, 5n, 0n), x.add3(9223372036854775807n, 0n, 0n), x.add3(-(2n ** 62n), -(2n ** 62n), 0n)];
out.mix = [x.mix(3n, 4n, 1.5, 1n), x.mix(3n, 4n, 1.5, 0n), x.mix(-2n, 255n, 0.25, 1n)];
out.big = [x.is_big(1000n), x.is_big(1001n), x.is_big(-1n)];
out.next = [x.next_char(97n), x.next_char(0x1F600n)];
const before = live();
const strs = [];
for (const s of ["", "hello", "héllo \u{1F600}"]) {
    const a = put(s);
    const r = x.shout(a);
    strs.push(new TextDecoder().decode(raw(r)));
    x.siq_release(r);
    out.len ??= [];
    out.len.push(x.echo_len(a));
    x.siq_release(a);
}
out.shout = strs;
const bs = put(new Uint8Array([1, 2, 3, 250]));
out.total = x.total(bs);
const rv = x.reverse(bs);
out.reverse = Array.from(raw(rv));
x.siq_release(rv);
x.siq_release(bs);
for (let i = 0; i < 2000; i++) {
    const a = put("x".repeat(i % 50));
    x.siq_release(x.shout(a));
    x.siq_release(a);
}
out.leaked_blocks = Number(live() - before);
try {
    x.halve_checked(-1n);
    out.trap = "none";
} catch (e) {
    out.trap = String(e.message);
}
out.half = x.halve_checked(9n);
console.log(JSON.stringify(out, (k, v) => (typeof v === "bigint" ? "b" + v : v)));
