// Runs a WASI preview 1 module under node's `wasi`, as `wasmtime` would: node wasm_node.mjs module.wasm [args...]
// The module's arguments start with its own name; the environment is the process's; the exit status is the
// module's (`proc_exit`), 134 when the engine traps. It runs on a worker with a 64 MiB stack, for deep recursion.
import { readFile } from "node:fs/promises";
import { WASI } from "node:wasi";
import { Worker, isMainThread, workerData, parentPort } from "node:worker_threads";
import process from "node:process";

if (isMainThread) {
    const worker = new Worker(new URL(import.meta.url), { workerData: process.argv.slice(2), resourceLimits: { stackSizeMb: 64 } });
    worker.on("message", (code) => (process.exitCode = code));
    worker.on("error", (e) => {
        console.error(String(e));
        process.exitCode = 134;
    });
} else {
    const wasi = new WASI({ version: "preview1", args: workerData, env: process.env, returnOnExit: true });
    const module = await WebAssembly.compile(await readFile(workerData[0]));
    const instance = await WebAssembly.instantiate(module, wasi.getImportObject());
    parentPort.postMessage(wasi.start(instance));
}
