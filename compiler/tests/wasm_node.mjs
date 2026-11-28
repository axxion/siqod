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
    const wasi = new WASI({ version: "preview1", args: workerData, env: process.env, returnOnExit: true });
    const module = await WebAssembly.compile(await readFile(workerData[0]));
    const instance = await WebAssembly.instantiate(module, wasi.getImportObject());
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
