// Runs a WASI preview 1 module under node's `wasi`, as `wasmtime` would: node wasm_node.mjs module.wasm [args...]
// The module's arguments start with its own name; the environment is the process's; the exit status is the
// module's (`proc_exit`), 134 when the engine traps; a runaway recursion (the engine's stack ran out: a `RangeError`)
// ends as it does natively, with `error: stack overflow: recursion too deep` and status 101 (6.3b2a). It runs on a
// worker with a 64 MiB stack, for deep recursion.
import { readFile } from "node:fs/promises";
import { WASI } from "node:wasi";
import { Worker, isMainThread, workerData, parentPort } from "node:worker_threads";
import process from "node:process";

if (isMainThread) {
    const worker = new Worker(new URL(import.meta.url), { workerData: process.argv.slice(2), resourceLimits: { stackSizeMb: 64 } });
    worker.on("message", (m) => {
        if (typeof m === "object") process.stderr.write(m.text);
        process.exitCode = typeof m === "object" ? m.code : m;
    });
    worker.on("error", (e) => {
        console.error(String(e));
        process.exitCode = 134;
    });
} else {
    // Windows can pass Path to the case-sensitive worker and WASI environment.
    const env = { ...process.env };
    if (process.platform === "win32") {
        const key = Object.keys(env).find((k) => k.toUpperCase() === "PATH");
        if (key && key !== "PATH") {
            env.PATH = env[key];
            delete env[key];
        }
    }
    const wasi = new WASI({ version: "preview1", args: workerData, env, returnOnExit: true });
    const module = await WebAssembly.compile(await readFile(workerData[0]));
    // A pipe that node (or its parent) made non-blocking answers a write that finds it full with EAGAIN (WASI errno 6) and nothing written; the
    // runtime's `write_bytes` gives up on any error, so a reader slower than the module (a loaded host) cut the output short with status 0. Write
    // again, after a short wait, until the pipe takes it.
    // node before 20 has no `getImportObject`: its `wasiImport` is the same table
    const imports = wasi.getImportObject ? wasi.getImportObject() : { wasi_snapshot_preview1: wasi.wasiImport };
    const sys = imports.wasi_snapshot_preview1;
    const fdWrite = sys.fd_write;
    const nap = new Int32Array(new SharedArrayBuffer(4));
    // `SIQ_WASM_NO_RETRY=1` leaves the error to the module, as `wasmtime` would, and makes the pipe hard on it, on every host (a pipe of Windows blocks,
    // one of Unix is full only when the reader is slow): every second write answers EAGAIN with nothing written, and a write that goes through takes
    // 4096 bytes at most. The test (`wasm_flush.rs`) shows that the runtime of the module waits and writes the rest.
    let memory;
    if (process.env.SIQ_WASM_NO_RETRY) {
        let calls = 0;
        sys.fd_write = (fd, iovs, n, written) => {
            if (++calls % 2 === 1) return 6;
            const v = new DataView(memory.buffer);
            if (n > 0 && v.getUint32(iovs + 4, true) > 4096) v.setUint32(iovs + 4, 4096, true);
            return fdWrite(fd, iovs, 1, written);
        };
    } else {
        sys.fd_write = (...args) => {
            for (;;) {
                const r = fdWrite(...args);
                if (r !== 6) return r;
                Atomics.wait(nap, 0, 0, 1);
            }
        };
    }
    const instance = await WebAssembly.instantiate(module, imports);
    memory = instance.exports.memory;
    try {
        parentPort.postMessage(wasi.start(instance));
    } catch (e) {
        if (e instanceof RangeError && /call stack size/i.test(e.message)) {
            parentPort.postMessage({ code: 101, text: "error: stack overflow: recursion too deep\n" });
        } else {
            throw e;
        }
    }
}
