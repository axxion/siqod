// The browser host of a Siqod program (`siq build --target wasm --web`), written next to the module by `siq` itself:
// no bundler, no npm, no dependency. It instantiates the module, gives it the eight imports of WASI preview 1
// (output, arguments, the environment, the clocks, `poll_oneoff` for sleeping, `proc_exit`), shows what the
// program prints on the page and how it ended, and, for a program that uses `std.web`, the `env` imports of
// `extern "host"` (the DOM, events, timers, `fetch`, local storage, a canvas) with the exported `event` function
// that the page calls back.
//
// A program that needs nothing of the page runs in a Worker, so that `time.sleep` and a long computation never
// block the page. A program with `env` imports runs on the page's own thread (the DOM is there): it runs to the
// end of `main` and then waits for events. The scheduler of `std.task` is a guest of this loop: `main` of a program
// that waits (`task.sleep`, channels, scopes) is a task, `_start` returns after the first run of the ready tasks,
// and the host calls the module's `host_drive` after `_start` and after every event, timer and answer, setting a
// timer for the milliseconds it returns (-1: none; 0: call again at once). `time.sleep` is the one thing that still
// blocks the page (`docs/design.md` §11).
//
// The page states (`window.siq`, and `data-siq-status` on the document): `running`, then `exited` (`code`) or
// `trapped` (the runtime's own traps end with status 101, and so does a runaway recursion, with the runtime's words
// `stack overflow: recursion too deep` as `trap`; `trap` has what the engine reported when the module itself failed
// in another way, status 134). `window.siq.done` is a promise of the end of `main`.
function siqCore() {
    class Exit {
        constructor(code) {
            this.code = code;
        }
    }
    const inWorker = typeof document === "undefined";
    function sleep(ms) {
        if (!(ms > 0)) return;
        if (inWorker && typeof SharedArrayBuffer !== "undefined") {
            try {
                Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
                return;
            } catch (e) {}
        }
        const end = performance.now() + ms;
        while (performance.now() < end) {}
    }
    // WASI preview 1, the part the runtime of the module uses. `mem()` is the module's memory.
    function wasi(mem, args, out) {
        const enc = new TextEncoder();
        const words = args.map((a) => enc.encode(a + "\0"));
        const view = () => new DataView(mem().buffer);
        const now = (id) => BigInt(Math.round(id === 0 ? Date.now() * 1e6 : performance.now() * 1e6));
        return {
            fd_write(fd, iovs, n, written) {
                const v = view();
                let total = 0;
                for (let i = 0; i < n; i++) {
                    const ptr = v.getUint32(iovs + 8 * i, true);
                    const len = v.getUint32(iovs + 8 * i + 4, true);
                    out(fd, new Uint8Array(mem().buffer, ptr, len).slice());
                    total += len;
                }
                v.setUint32(written, total, true);
                return 0;
            },
            // A page has no standard input: reading it finds the end at once.
            fd_read(fd, iovs, n, nread) {
                view().setUint32(nread, 0, true);
                return 0;
            },
            proc_exit(code) {
                throw new Exit(code);
            },
            args_sizes_get(argc, size) {
                const v = view();
                v.setUint32(argc, words.length, true);
                v.setUint32(size, words.reduce((s, w) => s + w.length, 0), true);
                return 0;
            },
            args_get(argv, buf) {
                const v = view();
                let at = buf;
                words.forEach((w, i) => {
                    v.setUint32(argv + 4 * i, at, true);
                    new Uint8Array(mem().buffer, at, w.length).set(w);
                    at += w.length;
                });
                return 0;
            },
            environ_sizes_get(count, size) {
                const v = view();
                v.setUint32(count, 0, true);
                v.setUint32(size, 0, true);
                return 0;
            },
            environ_get() {
                return 0;
            },
            random_get(buf, len) {
                // `crypto.getRandomValues` takes 65536 bytes at most.
                for (let at = 0; at < len; at += 65536) globalThis.crypto.getRandomValues(new Uint8Array(mem().buffer, buf + at, Math.min(65536, len - at)));
                return 0;
            },
            clock_time_get(id, _precision, out_time) {
                view().setBigUint64(out_time, now(id === 0 ? 0 : 1), true);
                return 0;
            },
            // A subscription is 48 bytes (user data, the kind at 8, a clock at 16 with its timeout at 24 and its flags at
            // 40), an event 32 (user data, the error at 8, the kind at 10). Only clocks are waited for.
            poll_oneoff(subs, events, n, count) {
                const v = view();
                let wait = Infinity;
                for (let i = 0; i < n; i++) {
                    const s = subs + 48 * i;
                    if (v.getUint8(s + 8) !== 0) continue;
                    let ns = v.getBigUint64(s + 24, true);
                    if (v.getUint16(s + 40, true) & 1) ns -= now(v.getUint32(s + 16, true) === 0 ? 0 : 1);
                    wait = Math.min(wait, Number(ns) / 1e6);
                }
                if (wait !== Infinity) sleep(wait);
                for (let i = 0; i < n; i++) {
                    const s = subs + 48 * i;
                    const e = events + 32 * i;
                    v.setBigUint64(e, v.getBigUint64(s, true), true);
                    v.setUint16(e + 8, 0, true);
                    v.setUint8(e + 10, v.getUint8(s + 8));
                }
                v.setUint32(count, n, true);
                return 0;
            },
        };
    }
    // Runs `_start`; the end is `{code}` (the program's status; a trap of the runtime is 101) or, when the engine itself
    // stopped the module (an out-of-bounds access, the stack), `{code: 134, trap: text}`.
    async function start(module, opts) {
        let memory = null;
        const env = Object.assign({}, opts.env || {});
        for (const i of WebAssembly.Module.imports(module)) {
            if (i.module === "env" && !(i.name in env)) {
                env[i.name] = () => {
                    throw new Error('the page does not provide `' + i.name + '` (an `extern "host"` function: add it to `siqImports.env` before the module starts)');
                };
            }
        }
        const instance = await WebAssembly.instantiate(module, {
            wasi_snapshot_preview1: wasi(() => memory, opts.args, opts.out),
            env,
        });
        memory = instance.exports.memory;
        if (opts.ready) opts.ready(instance);
        try {
            instance.exports._start();
            return { code: 0 };
        } catch (e) {
            return failure(e);
        }
    }
    function failure(e) {
        if (e instanceof Exit) return { code: e.code };
        // A runaway recursion ends the module as it ends native code: the words of the runtime's own trap and
        // status 101 (V8 and WebKit throw a `RangeError`, Firefox an `InternalError`); costs nothing per call.
        const text = String((e && e.message) || e);
        if (e && /call stack size|too much recursion/i.test(text) && (e instanceof RangeError || e.name === "InternalError")) {
            return { code: 101, trap: "stack overflow: recursion too deep" };
        }
        return { code: 134, trap: text };
    }
    return { Exit, start, failure, wasi };
}

// The worker's source: the core and a message handler.
function siqWorkerSource() {
    return (
        "const siqCore=" +
        siqCore.toString() +
        ";const core=siqCore();onmessage=async(e)=>{try{const module=await WebAssembly.compile(e.data.bytes);" +
        "const r=await core.start(module,{args:e.data.args,out:(fd,b)=>postMessage({t:'out',fd,bytes:b},[b.buffer])});" +
        "postMessage({t:'end',r})}catch(x){postMessage({t:'end',r:core.failure(x)})}};"
    );
}

(function () {
    if (typeof document === "undefined") return;
    const script = document.currentScript;
    const url = (script && script.dataset.wasm) || (script && script.src.replace(/\.js$/, ".wasm"));
    const el = (id, tag) => {
        let e = document.getElementById(id);
        if (!e) {
            e = document.createElement(tag);
            e.id = id;
            document.body.appendChild(e);
        }
        return e;
    };
    const outEl = el("siq-out", "pre");
    const statusEl = el("siq-status", "p");
    const siq = (window.siq = { status: "running", code: null, trap: null, stdout: "", stderr: "" });
    let finish;
    siq.done = new Promise((r) => (finish = r));
    const set = (status) => {
        siq.status = status;
        document.documentElement.dataset.siqStatus = status;
    };
    set("running");
    statusEl.textContent = "running";
    const decoders = [new TextDecoder(), new TextDecoder(), new TextDecoder()];
    const show = (fd, bytes) => {
        const text = decoders[fd === 2 ? 2 : 1].decode(bytes, { stream: true });
        if (fd === 2) {
            siq.stderr += text;
            const s = document.createElement("span");
            s.className = "siq-err";
            s.textContent = text;
            outEl.appendChild(s);
            console.error(text);
        } else {
            siq.stdout += text;
            outEl.appendChild(document.createTextNode(text));
            console.log(text);
        }
    };
    const ended = (r) => {
        siq.code = r.code;
        siq.trap = r.trap || null;
        if (r.trap) {
            set("trapped");
            statusEl.textContent = "trapped: " + r.trap + " (status " + r.code + ")";
        } else {
            set(r.code === 0 ? "exited" : "failed");
            statusEl.textContent = (r.code === 0 ? "exited" : "failed") + " with status " + r.code + (r.code === 101 ? " (a trap: see the message above)" : "");
        }
        finish(r);
    };
    const args = [url.replace(/^.*\//, "").replace(/\.wasm$/, "")].concat(new URLSearchParams(location.search).getAll("arg"));

    // ---- the page for `extern "host"` functions (std.web) ----
    // Runs the scheduler of `std.task` (set by `webImports`).
    let pageDrive = () => {};
    function webImports(getInstance, memory) {
        const dec = new TextDecoder();
        const enc = new TextEncoder();
        // The handles of elements (5.5f5): a handle is `generation * SLOTS + slot`; `release` frees the slot (a later handle reuses it with the next
        // generation), so a handle that was released resolves to an inert element and never to another one. A page keeps the DOM node of every live handle.
        const SLOTS = 1048576;
        const els = [null];
        const gens = [0];
        const free = [];
        let live = 0;
        const ids = new WeakMap();
        const ghost = document.createElement("div");
        const handle = (e) => {
            if (!e) return 0;
            let h = ids.get(e);
            if (h === undefined) {
                let slot = free.pop();
                if (slot === undefined) {
                    if (els.length >= SLOTS) throw new Error("std.web: more than " + SLOTS + " element handles are alive (release the ones the program is done with)");
                    slot = els.length;
                    els.push(null);
                    gens.push(0);
                }
                gens[slot]++;
                els[slot] = e;
                h = gens[slot] * SLOTS + slot;
                ids.set(e, h);
                live++;
            }
            return h;
        };
        // `window.siq.handles()`: how many element handles are alive (tools and tests that look for a leak).
        window.siq.handles = () => live;
        const unhandle = (h) => {
            const slot = h % SLOTS;
            if (slot < 1 || slot >= els.length || gens[slot] !== Math.floor(h / SLOTS) || !els[slot]) return 0;
            ids.delete(els[slot]);
            els[slot] = null;
            free.push(slot);
            live--;
            return 1;
        };
        const dv = () => new DataView(memory().buffer);
        // A string or buffer is the address of its object `[count | len | bytes]`.
        const len = (a) => Number(dv().getBigInt64(a + 8, true));
        const str = (a) => dec.decode(new Uint8Array(memory().buffer, a + 16, len(a)));
        let result = new Uint8Array(0);
        const text = (s) => {
            result = enc.encode(s);
            return result.length;
        };
        let event = null;
        let touchList = [];
        let frameNow = 0;
        let frameDt = 0;
        let response = { status: 0, body: "" };
        // A point of the page (client coordinates) in `target`: pixels of its own for a canvas, else CSS pixels from its corner.
        const place = (target, x, y) => {
            if (!target || !target.getBoundingClientRect) return [x, y];
            const r = target.getBoundingClientRect();
            const sx = target.tagName === "CANVAS" && target.width && r.width ? target.width / r.width : 1;
            const sy = target.tagName === "CANVAS" && target.height && r.height ? target.height / r.height : 1;
            return [(x - r.left) * sx, (y - r.top) * sy];
        };
        // The scheduler of `std.task`, when the program has one: run its ready tasks, then wait for its next deadline.
        let driveTimer = null;
        const failed = (e) => {
            const r = core.failure(e);
            show(2, enc.encode("error: " + (r.trap || "the program ended with status " + r.code) + " (in an event)\n"));
            ended(r);
        };
        const drive = () => {
            const ex = getInstance().exports;
            if (!ex.host_drive) return;
            if (driveTimer !== null) {
                clearTimeout(driveTimer);
                driveTimer = null;
            }
            const ms = Number(ex.host_drive());
            if (ms >= 0) {
                driveTimer = setTimeout(() => {
                    driveTimer = null;
                    try {
                        drive();
                    } catch (e) {
                        failed(e);
                    }
                }, ms);
            }
        };
        pageDrive = drive;
        // Runs handler `id`; false when the program failed in it.
        const call = (id) => {
            try {
                getInstance().exports.event(BigInt(id));
                drive();
                return true;
            } catch (e) {
                const r = core.failure(e);
                show(2, enc.encode("error: " + (r.trap || "the program ended with status " + r.code) + " (in an event)\n"));
                ended(r);
                return false;
            }
        };
        const listen = (target, type, id) =>
            target.addEventListener(
                type,
                (ev) => {
                    event = ev;
                    call(id);
                    event = null;
                },
                { passive: false },
            );
        const timers = new Map();
        let nextTimer = 1;
        const timer = (set, ms, id) => {
            const t = nextTimer++;
            timers.set(t, set(() => call(id), ms));
            return t;
        };
        // ---- sound (std.audio_web): an AudioContext made at the first gesture, an AudioWorklet that asks for blocks (a
        // ScriptProcessor where there is none), and the module's mixer that renders them (`audio_want`, `audio_push`).
        const sound = { ctx: null, node: null, id: -1, unlocked: false, want: 0, block: null, listening: false };
        const stats = (window.siq.audio = {
            state: "none",
            mode: "",
            pulls: 0,
            frames: 0,
            peak: 0,
            error: "",
            get time() {
                return sound.ctx ? sound.ctx.currentTime : 0;
            },
        });
        const AUDIO_EVENTS = ["pointerdown", "pointerup", "mousedown", "mouseup", "touchend", "click", "keydown"];
        const soundPull = (n) => {
            sound.want = n;
            sound.block = null;
            call(sound.id);
            const b = sound.block;
            sound.block = null;
            if (b) {
                stats.pulls++;
                stats.frames += n;
            }
            return b;
        };
        const soundWorklet =
            "class P extends AudioWorkletProcessor{constructor(){super();this.q=[];this.pos=0;this.have=0;this.out=0;" +
            "this.port.onmessage=(e)=>{this.q.push(e.data);this.have+=e.data.length/2;this.out=Math.max(0,this.out-1)}}" +
            "process(i,o){const L=o[0][0],R=o[0][1]||o[0][0];const n=L.length;let k=0;" +
            "while(k<n&&this.q.length){const b=this.q[0],f=b.length/2;while(k<n&&this.pos<f){L[k]=b[2*this.pos];R[k]=b[2*this.pos+1];k++;this.pos++;this.have--}" +
            "if(this.pos>=f){this.q.shift();this.pos=0}}" +
            "while(this.have+this.out*1024<3072&&this.out<4){this.out++;this.port.postMessage(1024)}return true}}" +
            "registerProcessor('siq-audio',P)";
        const soundScript = (ctx) => {
            const node = ctx.createScriptProcessor(1024, 0, 2);
            node.onaudioprocess = (ev) => {
                const L = ev.outputBuffer.getChannelData(0);
                const R = ev.outputBuffer.getChannelData(1);
                const b = soundPull(L.length);
                for (let k = 0; k < L.length; k++) {
                    L[k] = b ? b[2 * k] : 0;
                    R[k] = b ? b[2 * k + 1] : 0;
                }
            };
            node.connect(ctx.destination);
            sound.node = node;
            stats.mode = "script";
        };
        const soundStart = (ctx) => {
            if (!ctx.audioWorklet || typeof AudioWorkletNode === "undefined") return soundScript(ctx);
            const url = URL.createObjectURL(new Blob([soundWorklet], { type: "text/javascript" }));
            ctx.audioWorklet
                .addModule(url)
                .then(() => {
                    const node = new AudioWorkletNode(ctx, "siq-audio", { numberOfInputs: 0, outputChannelCount: [2] });
                    node.port.onmessage = (ev) => {
                        const b = soundPull(ev.data);
                        if (b) node.port.postMessage(b, [b.buffer]);
                    };
                    node.connect(ctx.destination);
                    sound.node = node;
                    stats.mode = "worklet";
                })
                .catch((x) => {
                    stats.error = String(x);
                    soundScript(ctx);
                });
        };
        const soundUnlock = (ev) => {
            try {
                if (!sound.ctx) {
                    const C = window.AudioContext || window.webkitAudioContext;
                    try {
                        sound.ctx = new C({ sampleRate: 44100, latencyHint: "interactive" });
                    } catch (x) {
                        sound.ctx = new C();
                    }
                    sound.ctx.onstatechange = () => {
                        stats.state = sound.ctx.state;
                        if (sound.ctx.state === "running") sound.unlocked = true;
                    };
                    stats.state = sound.ctx.state;
                    soundStart(sound.ctx);
                }
                if (sound.ctx.state !== "running") {
                    const r = sound.ctx.resume();
                    if (r && r.catch) r.catch(() => {});
                }
                if (ev && ev.isTrusted) sound.unlocked = true;
                if (sound.ctx.state === "running") sound.unlocked = true;
            } catch (x) {
                stats.error = String(x);
            }
        };
        // The game controllers (`std.input_web`): `pad_slot` takes the snapshot of slot `i` of `navigator.getGamepads()` (1 for a connected pad of the standard
        // mapping, 2 for a connected pad of another layout, else 0), `pad_value` reads it: 0 the buttons as a mask in `std.input`'s order, 1 to 4 the sticks (y down), 5 and 6 the triggers, in thousandths.
        const padSnap = [];
        const PAD_BIT = [0, 1, 2, 3, 4, 5, -1, -1, 6, 7, 9, 10, 11, 12, 13, 14, 8];
        const thousandths = (v) => Math.round(Math.max(-1, Math.min(1, v || 0)) * 1000);
        const e = (n) => {
            if (!n) return null;
            const slot = n % SLOTS;
            return (slot < els.length && gens[slot] === Math.floor(n / SLOTS) && els[slot]) || ghost;
        };
        // ---- requests, observers, sockets, forms and files (`web_x`). Each answer to the program is an event of its own (`reply`, `message`, `intersect`, `progress`, `file`) that the
        // handler reads with `event_int`, `event_str` and `event_bytes`.
        const fire = (id, ev) => {
            event = ev;
            const ok = call(id);
            event = null;
            return ok;
        };
        const requests = new Map();
        let nextRequest = 1;
        let stash = [];
        const sockets = [null];
        const sources = [null];
        const observers = [null];
        const forms = [null];
        const files = [null];
        const fileIds = new Map();
        const fileId = (f) => {
            if (!fileIds.has(f)) {
                fileIds.set(f, files.length);
                files.push(f);
            }
            return fileIds.get(f);
        };
        const headerText = (pairs) => pairs.map((p) => p[0].toLowerCase() + ": " + p[1]).join("\n");
        const reply = (status, body, headers, reason) => ({ type: "reply", status, ok: status >= 200 && status < 300 ? 1 : 0, body, headers, reason });
        // meta: method, credentials, cache, redirect, url, then the headers one to a line.
        const parseMeta = (m) => {
            const lines = str(m).split("\n");
            const hs = [];
            for (const h of lines.slice(5)) {
                const k = h.indexOf(":");
                if (k > 0) hs.push([h.slice(0, k).trim(), h.slice(k + 1).trim()]);
            }
            return { method: lines[0], creds: lines[1], cache: lines[2], redirect: lines[3], url: lines[4], headers: hs };
        };
        const collect = (root) => {
            const f = new FormData();
            for (const c of root.querySelectorAll("input,textarea,select")) {
                if (!c.name || c.disabled) continue;
                if (c.type === "file") {
                    for (const x of c.files || []) f.append(c.name, x);
                } else if ((c.type === "checkbox" || c.type === "radio") && !c.checked) {
                } else f.append(c.name, c.value);
            }
            return f;
        };
        const ext = (op, a, b, c, d, s, t) => {
            try {
                switch (op) {
                    case 1: {
                        const m = parseMeta(s);
                        const rid = nextRequest++;
                        const ctl = new AbortController();
                        const st = { reason: "", timer: null, abort: () => ((st.reason = st.reason || "aborted"), ctl.abort()) };
                        requests.set(rid, st);
                        const init = { method: m.method, signal: ctl.signal };
                        if (m.creds) init.credentials = m.creds;
                        if (m.cache) init.cache = m.cache;
                        if (m.redirect) init.redirect = m.redirect;
                        if (m.headers.length) init.headers = m.headers;
                        if (d > 0) init.body = forms[d];
                        else if (m.method !== "GET" && m.method !== "HEAD") init.body = str(t);
                        if (b > 0) st.timer = setTimeout(() => ((st.reason = "timeout"), ctl.abort()), b);
                        fetch(m.url, init)
                            .then(async (r) => {
                                const hs = [];
                                r.headers.forEach((v, k) => hs.push([k, v]));
                                // c 1: the body as bytes (`event_bytes`), for `std.web_http`.
                                if (c === 1) return Object.assign(reply(r.status, "", headerText(hs), ""), { bytes: new Uint8Array(await r.arrayBuffer()) });
                                return reply(r.status, await r.text(), headerText(hs), "");
                            })
                            .catch((x) => reply(0, st.reason || String(x), "", st.reason || "network"))
                            .then((r) => {
                                clearTimeout(st.timer);
                                requests.delete(rid);
                                fire(a, r);
                            });
                        return rid;
                    }
                    case 2: {
                        const st = requests.get(a);
                        if (st) st.abort();
                        return 0;
                    }
                    case 3:
                        stash = Array.from((a ? e(a) : document).querySelectorAll(str(s)));
                        return stash.length;
                    case 34:
                        return handle((a ? e(a) : document).querySelector(str(s)));
                    case 4:
                        return handle(stash[a]);
                    case 5:
                        return handle(e(a).closest(str(s)));
                    case 6:
                        return handle(e(a).parentElement);
                    case 7:
                        stash = Array.from(e(a).children);
                        return stash.length;
                    case 8:
                        return e(a).matches(str(s)) ? 1 : 0;
                    case 9:
                        return e(a).contains(e(b)) ? 1 : 0;
                    case 10:
                        return event && event.target && event.target.nodeType === 1 ? handle(event.target) : 0;
                    case 11: {
                        const el = e(a);
                        const at = observers.length;
                        const io = new IntersectionObserver(
                            (entries) => {
                                for (const en of entries) if (!fire(b, { type: "intersect", visible: en.isIntersecting ? 1 : 0, ratio: en.intersectionRatio, target: en.target })) break;
                            },
                            { rootMargin: str(s) || "0px", threshold: Number(str(t)) || 0 },
                        );
                        observers.push(io);
                        io.observe(el);
                        return at;
                    }
                    case 40:
                        return unhandle(a);
                    case 41:
                        return live;
                    case 43: {
                        // A request whose body comes in pieces: handler a gets a `head` event (status, headers) and then a `chunk` event with the bytes of each piece
                        // (`event_bytes`), and handler c the final reply (no body) when the stream ended, failed or was aborted. b is the time limit.
                        const m = parseMeta(s);
                        const rid = nextRequest++;
                        const ctl = new AbortController();
                        const st = { reason: "", timer: null, abort: () => ((st.reason = st.reason || "aborted"), ctl.abort()) };
                        requests.set(rid, st);
                        const init = { method: m.method, signal: ctl.signal };
                        if (m.creds) init.credentials = m.creds;
                        if (m.cache) init.cache = m.cache;
                        if (m.redirect) init.redirect = m.redirect;
                        if (m.headers.length) init.headers = m.headers;
                        if (m.method !== "GET" && m.method !== "HEAD") init.body = str(t);
                        if (b > 0) st.timer = setTimeout(() => ((st.reason = "timeout"), ctl.abort()), b);
                        (async () => {
                            let status = 0;
                            let hs = "";
                            try {
                                const r = await fetch(m.url, init);
                                const pairs = [];
                                r.headers.forEach((v, k) => pairs.push([k, v]));
                                status = r.status;
                                hs = headerText(pairs);
                                fire(a, { type: "head", status, ok: status >= 200 && status < 300 ? 1 : 0, headers: hs, bytes: new Uint8Array(0) });
                                const rd = r.body ? r.body.getReader() : null;
                                for (;;) {
                                    const x = rd ? await rd.read() : { done: true };
                                    if (x.done) break;
                                    fire(a, { type: "chunk", status, bytes: x.value });
                                }
                                return reply(status, "", hs, "");
                            } catch (x) {
                                return reply(status, st.reason || String(x), hs, st.reason || "network");
                            }
                        })().then((r) => {
                            clearTimeout(st.timer);
                            requests.delete(rid);
                            fire(c, r);
                        });
                        return rid;
                    }
                    case 44: {
                        // A MutationObserver on element a (flags c: 1 attributes, 2 child list, 4 text, 8 the whole subtree): handler b runs once per record, after the
                        // code that changed the page returned, with `kind`, the element (`target`), the attribute's `name` and `value`, and the `added` and `removed` counts.
                        const el = e(a);
                        const at = observers.length;
                        const mo = new MutationObserver((records) => {
                            for (const r of records) {
                                const tn = r.target.nodeType === 1 ? r.target : r.target.parentElement;
                                const name = r.attributeName || "";
                                const rec = { type: "mutation", kind: r.type, target: tn, name, value: name && tn.hasAttribute(name) ? tn.getAttribute(name) : "", added: r.addedNodes.length, removed: r.removedNodes.length };
                                if (!fire(b, rec)) break;
                            }
                        });
                        mo.observe(el, { attributes: !!(c & 1), childList: !!(c & 2), characterData: !!(c & 4), subtree: !!(c & 8) });
                        observers.push(mo);
                        return at;
                    }
                    case 12:
                        if (observers[a]) observers[a].disconnect();
                        observers[a] = null;
                        return 0;
                    case 13: {
                        const at = sockets.length;
                        let w = null;
                        try {
                            w = new WebSocket(str(s));
                            w.binaryType = "arraybuffer";
                        } catch (x) {
                            sockets.push(null);
                            setTimeout(() => fire(a, { type: "close", code: 1006, reason: String(x), clean: 0 }), 0);
                            return at;
                        }
                        sockets.push(w);
                        w.onopen = () => fire(a, { type: "open" });
                        w.onmessage = (m) => fire(a, typeof m.data === "string" ? { type: "message", data: m.data, binary: 0 } : { type: "message", data: "", binary: 1, bytes: new Uint8Array(m.data) });
                        w.onclose = (m) => fire(a, { type: "close", code: m.code, reason: m.reason, clean: m.wasClean ? 1 : 0 });
                        return at;
                    }
                    case 14: {
                        const w = sockets[a];
                        if (!w || w.readyState !== 1) return 0;
                        w.send(str(s));
                        return 1;
                    }
                    case 15:
                        if (sockets[a]) sockets[a].close(b, str(s) || undefined);
                        return 0;
                    case 35:
                        return sockets[a] ? sockets[a].readyState : 3;
                    case 16: {
                        const es = new EventSource(str(s), { withCredentials: b !== 0 });
                        const at = sources.length;
                        sources.push(es);
                        const send = (name) => (m) => fire(a, { type: name, data: m.data === undefined ? "" : m.data, lastEventId: m.lastEventId || "" });
                        es.onopen = () => fire(a, { type: "open", data: "" });
                        es.onerror = () => fire(a, { type: "error", data: "" });
                        es.onmessage = send("message");
                        for (const n of str(t).split("\n")) if (n) es.addEventListener(n, send(n));
                        return at;
                    }
                    case 17:
                        if (sources[a]) {
                            sources[a].onopen = sources[a].onerror = sources[a].onmessage = null;
                            sources[a].close();
                            sources[a] = null;
                        }
                        return 0;
                    case 18:
                        forms.push(new FormData());
                        return forms.length - 1;
                    case 19: {
                        const el = e(a);
                        forms.push(el instanceof HTMLFormElement ? new FormData(el) : collect(el));
                        return forms.length - 1;
                    }
                    case 20:
                        if (b) forms[a].append(str(s), str(t));
                        else forms[a].set(str(s), str(t));
                        return 0;
                    case 21:
                        forms[a].append(str(s), files[b]);
                        return 0;
                    case 22: {
                        const v = forms[a].get(str(s));
                        return v === null ? -1 : text(v instanceof File ? v.name : String(v));
                    }
                    case 23:
                        return Array.from(forms[a].keys()).length;
                    case 24:
                        stash = Array.from(e(a).files || []);
                        return stash.length;
                    case 25:
                        return fileId(stash[a]);
                    case 26:
                        return files[a].size;
                    case 27:
                        return text(files[a].name);
                    case 28:
                        return text(files[a].type || "");
                    case 29:
                        files[a]
                            .arrayBuffer()
                            .then((buf) => new Uint8Array(buf), () => new Uint8Array(0))
                            .then((bytes) => fire(b, { type: "file", bytes }));
                        return 0;
                    case 31:
                        result = event && event.bytes ? event.bytes : new Uint8Array(0);
                        return result.length;
                    case 36: {
                        const m = parseMeta(s);
                        const rid = nextRequest++;
                        const x = new XMLHttpRequest();
                        const st = { abort: () => x.abort() };
                        requests.set(rid, st);
                        x.open(m.method, m.url);
                        for (const h of m.headers) x.setRequestHeader(h[0], h[1]);
                        x.withCredentials = m.creds === "include";
                        if (c > 0) x.timeout = c;
                        x.upload.onprogress = (p) => fire(a, { type: "progress", loaded: p.loaded, total: p.lengthComputable ? p.total : 0 });
                        const end = (reason) => {
                            requests.delete(rid);
                            const hs = x
                                .getAllResponseHeaders()
                                .split(/\r?\n/)
                                .filter((l) => l)
                                .join("\n");
                            fire(b, reply(reason ? 0 : x.status, reason || x.responseText, reason ? "" : hs, reason));
                        };
                        x.onload = () => end("");
                        x.onerror = () => end("network");
                        x.ontimeout = () => end("timeout");
                        x.onabort = () => end("aborted");
                        x.send(forms[d]);
                        return rid;
                    }
                }
            } catch (x) {
                console.error("std.web: " + x);
            }
            return 0;
        };
        return {
            // Starts listening for the first gesture; 1 when the page has WebAudio, else 0.
            audio_attach: (id) => {
                if (!(window.AudioContext || window.webkitAudioContext)) return 0;
                sound.id = id;
                if (!sound.listening) {
                    sound.listening = true;
                    for (const t of AUDIO_EVENTS) window.addEventListener(t, soundUnlock, { capture: true, passive: true });
                }
                return 1;
            },
            pad_slot: (i) => {
                let g = null;
                try {
                    const list = navigator.getGamepads ? navigator.getGamepads() : [];
                    g = list && list[i];
                } catch (x) {
                    g = null;
                }
                padSnap[i] = g && g.connected ? g : null;
                return padSnap[i] ? (g.mapping === "standard" ? 1 : 2) : 0;
            },
            pad_value: (i, k) => {
                const g = padSnap[i];
                if (!g) return 0;
                // A pad of another layout: the numbers of its controls (10 buttons, 11 axes), its vendor and product (12, 13) and each control by its own index
                // (100 and up a button, 200 and up an axis), for the mapping tables of `std.input_map`.
                if (k >= 10) {
                    if (k === 10) return g.buttons.length;
                    if (k === 11) return g.axes.length;
                    if (k === 12 || k === 13) {
                        const id = String(g.id || "");
                        const m = /vendor:\s*([0-9a-f]{4}).*product:\s*([0-9a-f]{4})/i.exec(id) || /^([0-9a-f]{4})-([0-9a-f]{4})/i.exec(id);
                        return m ? parseInt(m[k === 12 ? 1 : 2], 16) : 0;
                    }
                    if (k >= 200) return thousandths(g.axes[k - 200]);
                    const b = g.buttons[k - 100];
                    return b ? thousandths(b.pressed && !(b.value > 0) ? 1 : b.value) : 0;
                }
                if (k === 0) {
                    let m = 0;
                    for (let b = 0; b < PAD_BIT.length && b < g.buttons.length; b++) if (PAD_BIT[b] >= 0 && (g.buttons[b].pressed || g.buttons[b].value > 0.5)) m |= 1 << PAD_BIT[b];
                    return m;
                }
                if (k <= 4) return thousandths(g.axes[k - 1]);
                const t = g.buttons[k === 5 ? 6 : 7];
                return t ? thousandths(t.value) : 0;
            },
            pad_vibrate: (i, low, high) => {
                const g = padSnap[i];
                const a = g && g.vibrationActuator;
                if (!a) return;
                try {
                    const r = low > 0 || high > 0 ? a.playEffect("dual-rumble", { startDelay: 0, duration: 5000, weakMagnitude: low / 1000, strongMagnitude: high / 1000 }) : a.reset();
                    if (r && r.catch) r.catch(() => {});
                } catch (x) {}
            },
            audio_state: () => (sound.unlocked ? 1 : 0),
            audio_want: () => sound.want,
            // A block of `frames` stereo frames of 16-bit samples, read from the module's memory at once.
            audio_push: (buf, frames) => {
                const src = new Int16Array(memory().buffer, buf + 16, frames * 2);
                const out = new Float32Array(frames * 2);
                let peak = 0;
                for (let k = 0; k < out.length; k++) {
                    const v = src[k] / 32768;
                    out[k] = v;
                    const a = v < 0 ? -v : v;
                    if (a > peak) peak = a;
                }
                if (peak > stats.peak) stats.peak = peak;
                sound.block = out;
            },
            web_log: (m) => console.log(str(m)),
            web_error: (m) => console.error(str(m)),
            web_result_read: (buf) => {
                new Uint8Array(memory().buffer, buf + 16, Math.min(len(buf), result.length)).set(result.subarray(0, len(buf)));
                return result.length;
            },
            web_body: () => handle(document.body),
            web_query: (sel) => handle(document.querySelector(str(sel))),
            web_create: (tag) => handle(document.createElement(str(tag))),
            web_set_text: (n, t) => void (e(n).textContent = str(t)),
            web_text: (n) => text(e(n).textContent),
            web_set_attr: (n, k, v) => void e(n).setAttribute(str(k), str(v)),
            web_attr: (n, k) => (e(n).hasAttribute(str(k)) ? text(e(n).getAttribute(str(k))) : -1),
            web_set_prop: (n, k, v) => void (e(n)[str(k)] = str(v)),
            web_prop: (n, k) => text(String(e(n)[str(k)])),
            web_set_style: (n, k, v) => void e(n).style.setProperty(str(k), str(v)),
            web_append: (p, c) => void e(p).appendChild(e(c)),
            web_remove: (n) => void e(n).remove(),
            web_clear: (n) => void e(n).replaceChildren(),
            web_focus: (n) => void e(n).focus(),
            // Not passive: a game handler may stop the page from scrolling on a touch or a wheel turn.
            web_on: (n, type, id) => void listen(e(n), str(type), id),
            web_on_target: (kind, type, id) => void listen(kind === 1 ? window : document, str(type), id),
            web_event_int: (k) => {
                const v = event ? event[str(k)] : 0;
                return typeof v === "boolean" ? +v : Math.trunc(Number(v) || 0);
            },
            // A number of the event with three decimals, as an integer (1234 is 1.234).
            web_event_milli: (k) => {
                const v = event ? event[str(k)] : 0;
                return Math.round((typeof v === "boolean" ? +v : Number(v) || 0) * 1000);
            },
            // The place of the event (axis 0: x, 1: y) in the target the handler was set on: pixels of a canvas (its own
            // width and height, however the page scales it), CSS pixels of any other element, the window's for `window` and
            // `document`; with three decimals.
            web_event_pos: (axis) => {
                if (!event) return 0;
                const t = event.clientX === undefined && event.changedTouches && event.changedTouches.length ? event.changedTouches[0] : event;
                if (axis < 2) return Math.round(place(event.currentTarget, t.clientX || 0, t.clientY || 0)[axis] * 1000);
                // Axes 2 and 3: CSS pixels from the corner of the element (the window's for `window` and `document`), 4 and 5: device pixels.
                const g = event.currentTarget;
                const r = g && g.getBoundingClientRect ? g.getBoundingClientRect() : { left: 0, top: 0 };
                const css = [(t.clientX || 0) - r.left, (t.clientY || 0) - r.top][axis & 1];
                return Math.round(css * (axis < 4 ? 1 : devicePixelRatio) * 1000);
            },
            // The touches of the event (kind 0: all that touch the screen, 1: those that changed), kept for `web_touch_field`;
            // the number of them.
            web_event_touches: (kind) => {
                const list = event ? (kind === 0 ? event.touches : event.changedTouches) : null;
                touchList = [];
                for (let i = 0; list && i < list.length; i++) {
                    const t = list[i];
                    const p = place(event.currentTarget, t.clientX, t.clientY);
                    touchList.push([t.identifier, Math.round(p[0] * 1000), Math.round(p[1] * 1000)]);
                }
                return touchList.length;
            },
            web_touch_field: (i, f) => (touchList[i] ? touchList[i][f] : 0),
            web_event_str: (k) => {
                const name = str(k);
                if (name === "clipboardText") return text(event && event.clipboardData ? event.clipboardData.getData("text/plain") : "");
                return text(event && event[name] !== undefined && event[name] !== null ? String(event[name]) : "");
            },
            // The size of an element (`std.web` `on_resize`, `follow_client_size`): a ResizeObserver whose entries are events of their own with the CSS size
            // (`width`, `height`) and the device pixels (`deviceWidth`, `deviceHeight`: the box the page measured, else the CSS size times the ratio); a canvas
            // that follows gets those pixels first.
            web_observe_resize: (n, follow, id) => {
                const el = e(n);
                if (typeof ResizeObserver === "undefined") return;
                const ro = new ResizeObserver((entries) => {
                    const en = entries[entries.length - 1];
                    const cb = en.contentBoxSize && (en.contentBoxSize[0] || en.contentBoxSize);
                    const w = cb && cb.inlineSize !== undefined ? cb.inlineSize : en.contentRect.width;
                    const h = cb && cb.blockSize !== undefined ? cb.blockSize : en.contentRect.height;
                    const db = en.devicePixelContentBoxSize && en.devicePixelContentBoxSize[0];
                    const dw = db ? db.inlineSize : Math.round(w * devicePixelRatio);
                    const dh = db ? db.blockSize : Math.round(h * devicePixelRatio);
                    if (follow && el.tagName === "CANVAS") {
                        if (el.width !== dw) el.width = dw;
                        if (el.height !== dh) el.height = dh;
                    }
                    event = { type: "resize", currentTarget: el, width: w, height: h, deviceWidth: dw, deviceHeight: dh, devicePixelRatio };
                    call(id);
                    event = null;
                });
                try {
                    ro.observe(el, { box: "device-pixel-content-box" });
                } catch (x) {
                    ro.observe(el);
                }
            },
            // Media queries: whether one matches, and a handler for its changes (the query "scale" is the device pixel ratio, which has no query of its own: it is
            // watched with the `resolution` of the moment, again after each change).
            web_media: (q) => (window.matchMedia && matchMedia(str(q)).matches ? 1 : 0),
            web_media_on: (q, id) => {
                if (!window.matchMedia) return;
                const query = str(q);
                const fire = (matches) => {
                    event = { type: "change", matches, devicePixelRatio };
                    call(id);
                    event = null;
                };
                if (query === "scale") {
                    const arm = () => {
                        const m = matchMedia("(resolution: " + devicePixelRatio + "dppx)");
                        const h = () => {
                            m.removeEventListener("change", h);
                            fire(true);
                            arm();
                        };
                        m.addEventListener("change", h);
                    };
                    arm();
                } else {
                    matchMedia(query).addEventListener("change", (ev) => fire(ev.matches));
                }
            },
            // The clipboard (op 0 writes `t`, 1 reads): the answer is an event with `ok` and `text`. A browser may never answer (a permission nobody is shown).
            web_clipboard: (op, t, id) => {
                const done = (ok, got) => {
                    event = { type: "clipboard", ok: ok ? 1 : 0, text: got || "" };
                    call(id);
                    event = null;
                };
                let p;
                try {
                    const c = navigator.clipboard;
                    p = c ? (op === 0 ? c.writeText(str(t)).then(() => "") : c.readText()) : Promise.reject(new Error("no clipboard"));
                } catch (x) {
                    p = Promise.reject(x);
                }
                p.then((got) => done(true, got), () => done(false, ""));
            },
            // In a `copy` or `cut` event: what the clipboard gets.
            web_event_set_clipboard: (t) => {
                if (event && event.clipboardData) {
                    event.clipboardData.setData("text/plain", str(t));
                    event.preventDefault();
                }
            },
            web_event_prevent: () => void (event && event.preventDefault()),
            web_timeout: (ms, id) => timer(setTimeout, ms, id),
            web_interval: (ms, id) => timer(setInterval, ms, id),
            web_frame: (id) => {
                const t = nextTimer++;
                timers.set(t, requestAnimationFrame((now) => {
                    frameNow = now;
                    call(id);
                }));
                return t;
            },
            // A loop of frames: `id` runs once per frame until the timer is cleared (or the program fails).
            web_frame_loop: (id) => {
                const t = nextTimer++;
                let last = null;
                const tick = (now) => {
                    frameDt = last === null ? 0 : now - last;
                    last = now;
                    frameNow = now;
                    if (call(id) && timers.has(t)) timers.set(t, requestAnimationFrame(tick));
                };
                timers.set(t, requestAnimationFrame(tick));
                return t;
            },
            // The time of the frame being drawn and the time since the one before (0 in the first), in microseconds.
            web_frame_info: (field) => Math.round((field === 0 ? frameNow : frameDt) * 1000),
            // A method of an element (`requestFullscreen`, `requestPointerLock`, `setPointerCapture` with a number as its
            // argument, none for a negative one), which may be refused (the page answers a gesture only): 1 when it ran.
            web_el_call: (n, name, arg) => {
                try {
                    const r = arg < 0 ? e(n)[str(name)]() : e(n)[str(name)](arg);
                    if (r && r.catch) r.catch(() => {});
                    return 1;
                } catch (x) {
                    return 0;
                }
            },
            web_doc_call: (name) => {
                try {
                    const r = document[str(name)]();
                    if (r && r.catch) r.catch(() => {});
                    return 1;
                } catch (x) {
                    return 0;
                }
            },
            // Whether the page is in fullscreen (0) or has the pointer locked (1).
            web_doc_state: (k) => (k === 0 ? +!!document.fullscreenElement : +!!document.pointerLockElement),
            // The window: 0 inner width, 1 inner height, 2 device pixel ratio (three decimals), 3 screen width, 4 screen height.
            web_window_info: (k) => (k === 0 ? innerWidth : k === 1 ? innerHeight : k === 2 ? Math.round(devicePixelRatio * 1000) : k === 3 ? screen.width : screen.height),
            web_clear_timer: (t) => {
                const h = timers.get(t);
                if (h !== undefined) {
                    clearTimeout(h);
                    clearInterval(h);
                    cancelAnimationFrame(h);
                    timers.delete(t);
                }
            },
            web_now: () => Math.round(performance.now()),
            web_fetch: (u, method, body, id) => {
                const init = { method: str(method) };
                if (str(method) !== "GET" && str(method) !== "HEAD") init.body = str(body);
                fetch(str(u), init)
                    .then(async (r) => ({ status: r.status, body: await r.text() }))
                    .catch((x) => ({ status: 0, body: String(x) }))
                    .then((r) => {
                        response = r;
                        call(id);
                    });
            },
            web_response_status: () => response.status,
            web_response_body: () => text(response.body),
            web_storage_get: (k) => {
                try {
                    const v = localStorage.getItem(str(k));
                    return v === null ? -1 : text(v);
                } catch (x) {
                    return -1;
                }
            },
            web_storage_set: (k, v) => {
                try {
                    localStorage.setItem(str(k), str(v));
                } catch (x) {}
            },
            web_storage_remove: (k) => {
                try {
                    localStorage.removeItem(str(k));
                } catch (x) {}
            },
            web_location: () => text(location.href),
            web_push_state: (u) => void history.pushState(null, "", str(u)),
            web_replace_state: (u) => void history.replaceState(null, "", str(u)),
            web_set_title: (t) => void (document.title = str(t)),
            // The rest of the page (`std.web`'s requests with headers, the DOM in more detail, observers, sockets, forms and uploads): one function, by number.
            web_x: (op, a, b, c, d, s, t) => ext(op, a, b, c, d, s, t),
            // Bytes: op 14 sends `data` as a binary message of socket `a`, op 32 copies the bytes the last `event_bytes` measured into `data`.
            web_xb: (op, a, data) => {
                if (op === 14) {
                    const w = sockets[a];
                    if (!w || w.readyState !== 1) return 0;
                    w.send(new Uint8Array(memory().buffer, data + 16, len(data)).slice());
                    return 1;
                }
                new Uint8Array(memory().buffer, data + 16, Math.min(len(data), result.length)).set(result.subarray(0, len(data)));
                return result.length;
            },
            web_canvas_new: (w, h) => {
                const c = document.createElement("canvas");
                c.width = w;
                c.height = h;
                return handle(c);
            },
            // The pixels `r | g << 8 | b << 16 | a << 24` of a `Buf[U32]` (std.gfx's own) are the bytes ImageData has.
            web_canvas_put: (n, buf, w, h, x, y) => {
                const image = new ImageData(new Uint8ClampedArray(memory().buffer, buf + 16, w * h * 4), w, h);
                e(n).getContext("2d").putImageData(image, x, y);
            },
        };
    }

    const core = siqCore();
    (async () => {
        let bytes;
        try {
            bytes = await (await fetch(url)).arrayBuffer();
        } catch (x) {
            statusEl.textContent = "cannot load " + url + " (a page opened from a file cannot fetch: serve this directory, for example with `python -m http.server`)";
            set("failed");
            finish({ code: 1, trap: String(x) });
            return;
        }
        let module;
        try {
            module = await WebAssembly.compile(bytes);
        } catch (x) {
            statusEl.textContent = "cannot compile " + url + ": " + x;
            set("failed");
            finish({ code: 1, trap: String(x) });
            return;
        }
        const wants = WebAssembly.Module.imports(module).some((i) => i.module === "env");
        if (!wants && typeof Worker !== "undefined") {
            const worker = new Worker(URL.createObjectURL(new Blob([siqWorkerSource()], { type: "text/javascript" })));
            worker.onmessage = (m) => {
                if (m.data.t === "out") show(m.data.fd, m.data.bytes);
                else ended(m.data.r);
            };
            worker.postMessage({ bytes, args });
            return;
        }
        let instance = null;
        const env = webImports(() => instance, () => instance.exports.memory);
        // What the program asks of the page is what `siqImports.env` (the page's own functions, given the module's i64 and
        // f64 values) and this file give; every host function of this file takes numbers and returns one.
        const mine = {};
        for (const k of Object.keys(env)) {
            mine[k] = (...a) => {
                const r = env[k](...a.map((x) => (typeof x === "bigint" ? Number(x) : x)));
                return typeof r === "number" ? BigInt(Math.trunc(r)) : 0n;
            };
        }
        const user = (window.siqImports && window.siqImports.env) || {};
        const r = await core.start(module, {
            args,
            out: show,
            env: Object.assign(mine, user),
            ready: (i) => {
                instance = i;
                // The module's exports for the page's own code (`@export(host)` functions): `siq.exports` as the module has them (numbers as `BigInt`), and
                // `siq.call(name, ...args)`, which turns a number into the `BigInt` and a text into an object of the module (`siq_alloc`, released after the call), calls the
                // export and then lets the scheduler run what the call started (a task, a timer): the module may call the page back through the same imports.
                window.siq.exports = i.exports;
                window.siq.call = (name, ...args) => {
                    const x = i.exports;
                    const held = [];
                    const conv = args.map((a) => {
                        if (typeof a === "string") {
                            const b = new TextEncoder().encode(a);
                            const h = x.siq_alloc(b.length);
                            new Uint8Array(x.memory.buffer, Number(h) + 16, b.length).set(b);
                            held.push(h);
                            return h;
                        }
                        return typeof a === "number" && Number.isInteger(a) ? BigInt(a) : a;
                    });
                    try {
                        return x[name](...conv);
                    } finally {
                        for (const h of held) x.siq_release(h);
                        pageDrive();
                    }
                };
            },
        });
        if (r.code === 0 && !r.trap) {
            try {
                pageDrive();
            } catch (x) {
                r.trap = String((x && x.message) || x);
                r.code = 134;
            }
        }
        for (const d of decoders) d.decode();
        ended(r);
    })();
})();
