// A host loop of the kind the page is (5.5d), under node: instantiates a module built with `--target wasm --web` from
// `tests/web/tasks.sq` (its page functions are stubs that record what the program does), calls `_start`, then calls
// the module's `host_drive` after `_start` and after every call into it, waits for the deadline it returns with a
// timer, and meanwhile calls `event` as a click would: node wasm_drive.mjs module.wasm
// It prints what the program wrote to its elements (`web_set_text`) and how many times the loop did other work.
import { readFile } from "node:fs/promises";
import { WASI } from "node:wasi";
import process from "node:process";

const path = process.argv[2];
const wasi = new WASI({ version: "preview1", args: [path], env: {}, returnOnExit: true });
const module = await WebAssembly.compile(await readFile(path));
let instance = null;
const memory = () => instance.exports.memory;
const str = (a0) => {
    const a = Number(a0);
    const v = new DataView(memory().buffer);
    const len = Number(v.getBigInt64(a + 8, true));
    return new TextDecoder().decode(new Uint8Array(memory().buffer, a + 16, len));
};
const written = [];
const handlers = [];
let elements = 0n;
// Every function of the page the module imports is a stub; the ones the example uses record what they are given.
const env = {};
for (const i of WebAssembly.Module.imports(module)) {
    if (i.module !== "env") continue;
    env[i.name] = () => 0n;
}
env.web_query = () => ++elements;
env.web_create = () => ++elements;
env.web_set_text = (el, text) => {
    written.push(str(text));
    return 0n;
};
env.web_on = (el, type, id) => {
    handlers.push(id);
    return 0n;
};
instance = await WebAssembly.instantiate(module, { ...(wasi.getImportObject ? wasi.getImportObject() : { wasi_snapshot_preview1: wasi.wasiImport }), env });
wasi.start(instance);
const ex = instance.exports;
if (!ex.host_drive || !ex.event) throw new Error("the module does not export host_drive and event");
let drives = 0;
let timer = null;
let otherWork = 0;
const drive = () => {
    if (timer !== null) clearTimeout(timer);
    timer = null;
    drives++;
    const ms = Number(ex.host_drive());
    if (ms >= 0) timer = setTimeout(drive, ms);
    return ms;
};
drive();
// The loop's other work: clicks (calls of `event` followed by a drive, as the page does) while the tasks wait.
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
for (let i = 0; i < 3; i++) {
    await sleep(10);
    ex.event(handlers[0]);
    drive();
    otherWork++;
}
for (let i = 0; i < 500 && !(written.length && written[written.length - 1].startsWith("main saw")); i++) await sleep(10);
console.log(JSON.stringify({ written, drives: drives > 4, otherWork, handlers: handlers.length }));
process.exit(0);
