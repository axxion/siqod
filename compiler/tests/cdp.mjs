// A small driver of a headless Chromium-family browser through the Chrome DevTools Protocol (5.5e6), for the tests of the browser target: it starts the
// browser with a debugging port of its own (nothing leaves 127.0.0.1), opens a page and gives the test what `--dump-dom` cannot: waiting for a condition
// instead of a slow answer that lets the page's time pass, real input events (`click`, `type`, `press`), the accessibility tree, a screenshot, and the
// console. Only node's own `WebSocket` and `fetch` (node 22 and later); no package.
//     const b = await launch(browserPath, { width: 800, height: 600 });
//     const page = await b.open("http://127.0.0.1:PORT/app.html");
//     await page.until("document.querySelector('#count')?.textContent === '3'");
//     await b.close();
import { spawn } from "node:child_process";
import { mkdtemp, rm, readFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

export async function launch(browser, opts = {}) {
    const dir = await mkdtemp(join(opts.scratch || tmpdir(), "cdp-"));
    const args = ["--headless=new", "--disable-gpu", "--no-sandbox", "--no-first-run", "--no-default-browser-check", "--disable-extensions", "--disable-background-networking", "--disable-component-update", "--disable-sync", "--mute-audio", "--use-mock-keychain", "--password-store=basic", "--remote-debugging-port=0", `--user-data-dir=${dir}`, `--window-size=${opts.width || 800},${opts.height || 600}`, ...(opts.args || []), "about:blank"];
    const child = spawn(browser, args, { stdio: "ignore" });
    // The port is written to DevToolsActivePort in the profile directory once the browser listens.
    let port = 0;
    for (let i = 0; i < 400 && !port; i++) {
        await sleep(50);
        try {
            port = Number((await readFile(join(dir, "DevToolsActivePort"), "utf8")).split("\n")[0]);
        } catch {}
    }
    if (!port) {
        child.kill();
        throw new Error("the browser did not open a debugging port");
    }
    const base = `http://127.0.0.1:${port}`;
    const targets = async () => (await (await fetch(`${base}/json/list`)).json()).filter((t) => t.type === "page");
    let first = null;
    for (let i = 0; i < 100 && !first; i++) {
        first = (await targets())[0];
        if (!first) await sleep(50);
    }
    const sessions = [];
    const b = {
        port,
        /// Opens `url` in a tab of its own (the first call uses the tab the browser started with), with the script `init` run before the page's own, and waits for its load event.
        async open(url, init = "") {
            const t = first ? first : await (await fetch(`${base}/json/new?about:blank`, { method: "PUT" })).json();
            first = null;
            const p = await session(t.webSocketDebuggerUrl);
            sessions.push(p);
            await p.send("Page.enable");
            await p.send("Runtime.enable");
            await p.send("Accessibility.enable");
            if (init) await p.send("Page.addScriptToEvaluateOnNewDocument", { source: init });
            await Promise.all([p.once("Page.loadEventFired"), p.send("Page.navigate", { url })]);
            return p;
        },
        async close() {
            for (const s of sessions) s.ws.close();
            child.kill();
            await new Promise((r) => (child.exitCode !== null ? r() : child.once("exit", r)));
            for (let i = 0; i < 20; i++) {
                try {
                    await rm(dir, { recursive: true, force: true });
                    break;
                } catch {
                    await sleep(100);
                }
            }
        },
    };
    return b;
}

async function session(url) {
    const ws = new WebSocket(url);
    await new Promise((res, rej) => {
        ws.onopen = res;
        ws.onerror = () => rej(new Error("no debugging connection"));
    });
    let next = 1;
    const pending = new Map();
    const waiting = new Map();
    const console_ = [];
    // A dead tab cannot answer an in-flight command or fire the load event.
    // Let the caller unwind and close its servers instead of waiting for the Rust watchdog.
    ws.onclose = (e) => {
        const err = new Error('debugging connection closed (' + e.code + ')');
        for (const p of pending.values()) p.rej(err);
        for (const w of waiting.values()) w.rej(err);
        pending.clear();
        waiting.clear();
    };
    ws.onmessage = (m) => {
        const msg = JSON.parse(m.data);
        if (msg.id) {
            const p = pending.get(msg.id);
            pending.delete(msg.id);
            if (msg.error) p.rej(new Error(`${p.method}: ${msg.error.message}`));
            else p.res(msg.result);
        } else {
            if (msg.method === "Runtime.consoleAPICalled") console_.push({ type: msg.params.type, text: msg.params.args.map((a) => a.value ?? a.description ?? "").join(" ") });
            if (msg.method === "Runtime.exceptionThrown") console_.push({ type: "exception", text: msg.params.exceptionDetails.exception?.description || msg.params.exceptionDetails.text });
            const w = waiting.get(msg.method);
            if (w) {
                waiting.delete(msg.method);
                w.res(msg.params);
            }
        }
    };
    const send = (method, params = {}) =>
        new Promise((res, rej) => {
            if (ws.readyState !== WebSocket.OPEN) return rej(new Error("debugging connection is closed"));
            const id = next++;
            pending.set(id, { res, rej, method });
            ws.send(JSON.stringify({ id, method, params }));
        });
    const p = {
        ws,
        send,
        console: console_,
        once: (method) => new Promise((res, rej) => waiting.set(method, { res, rej })),
        /// The value of the JavaScript expression (awaited), as JSON.
        async eval(expr) {
            const r = await send("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true });
            if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
            return r.result.value;
        },
        /// Waits until the expression is true (polling the page, in real time) or `ms` pass: the value, or an error.
        async until(expr, ms = 15000) {
            const end = Date.now() + ms;
            let last;
            while (Date.now() < end) {
                try {
                    last = await p.eval(expr);
                    if (last) return last;
                } catch (e) {
                    if (ws.readyState !== WebSocket.OPEN) throw e;
                    last = e.message;
                }
                await sleep(25);
            }
            throw new Error(`timed out waiting for ${expr} (last: ${last})`);
        },
        /// The centre of the first element that matches `selector`, in CSS pixels of the viewport.
        async centre(selector) {
            const c = await p.eval(`(() => { const e = document.querySelector(${JSON.stringify(selector)}); if (!e) return null; e.scrollIntoView({block:"center"}); const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`);
            if (!c) throw new Error(`no element ${selector}`);
            return c;
        },
        /// A real click (mouse move, press, release) on the element.
        async click(selector) {
            const [x, y] = await p.centre(selector);
            await send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y });
            await send("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", clickCount: 1 });
            await send("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button: "left", clickCount: 1 });
        },
        /// Types `text` as key events into the focused element.
        async type(text) {
            for (const ch of text) await send("Input.dispatchKeyEvent", { type: "char", text: ch });
        },
        /// A key press of a named key (`Enter`, `ArrowLeft`, `a`) with its key and down and up events.
        async press(key) {
            const codes = { Enter: 13, Escape: 27, Backspace: 8, Tab: 9, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40, " ": 32 };
            const vk = codes[key] || key.toUpperCase().charCodeAt(0);
            const text = key.length === 1 ? key : key === "Enter" ? "\r" : undefined;
            await send("Input.dispatchKeyEvent", { type: text ? "keyDown" : "rawKeyDown", key, windowsVirtualKeyCode: vk, text });
            await send("Input.dispatchKeyEvent", { type: "keyUp", key, windowsVirtualKeyCode: vk });
        },
        /// The accessibility tree as lines `role "name"` (the ignored nodes left out).
        async ax() {
            const { nodes } = await send("Accessibility.getFullAXTree");
            return nodes.filter((n) => !n.ignored).map((n) => `${n.role?.value ?? ""} ${JSON.stringify(n.name?.value ?? "")}`);
        },
        /// A screenshot as PNG bytes.
        async screenshot() {
            return Buffer.from((await send("Page.captureScreenshot", { format: "png" })).data, "base64");
        },
    };
    return p;
}
