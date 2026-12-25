// The page of `tests/web/app5.sq` on a real browser, driven through the debugging protocol (5.5e6): node cdp_app5.mjs BROWSER SITE_DIR
// It serves SITE_DIR and a small API on 127.0.0.1 (a second server answers without CORS headers, a third port is closed), opens the page, waits for what the page
// says instead of letting its time pass, presses a button with a real click, types with real keys, reads the accessibility tree, takes a screenshot, and prints
// `name=value` lines that the Rust test checks.
import http from "node:http";
import fs from "node:fs";
import net from "node:net";
import path from "node:path";
import { launch } from "./cdp.mjs";

const [, , browser, siteArg] = process.argv;
// `path.join` gives the separators of the system: the directory has to have them too for the prefix check below
const site = path.resolve(siteArg);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const kinds = { ".html": "text/html; charset=utf-8", ".js": "text/javascript", ".wasm": "application/wasm" };
const todos = ["tea"];
const hung = new Set();
const png = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0xff, 0x00, 0x80]);
const main = http.createServer(async (q, s) => {
    const url = q.url.split("?")[0];
    if (url === "/api/todos" && q.method === "GET") {
        s.writeHead(200, { "content-type": "application/json" });
        return s.end(JSON.stringify(todos));
    }
    if (url === "/api/todos" && q.method === "POST") {
        let body = "";
        for await (const c of q) body += c;
        todos.push(JSON.parse(body).title);
        s.writeHead(201, { "content-type": "application/json", "x-seen": q.headers["x-token"] || "none" });
        return s.end(JSON.stringify({ added: JSON.parse(body).title, count: todos.length }));
    }
    if (url === "/api/png") {
        s.writeHead(200, { "content-type": "image/png" });
        return s.end(png);
    }
    if (url === "/api/hang") {
        hung.add(s);
        return;
    }
    if (url === "/stream") {
        s.writeHead(200, { "content-type": "text/plain" });
        for (const piece of ["a", "b", "c"]) {
            s.write(piece);
            await sleep(100);
        }
        return s.end();
    }
    const f = path.join(site, url === "/" ? "app5.html" : url.slice(1));
    if (!f.startsWith(site) || !fs.existsSync(f) || fs.statSync(f).isDirectory()) {
        s.writeHead(404, { "content-type": "text/plain" });
        return s.end("no such thing");
    }
    s.writeHead(200, { "content-type": kinds[path.extname(f)] || "application/octet-stream" });
    s.end(fs.readFileSync(f));
});
const other = http.createServer((q, s) => {
    s.writeHead(200, { "content-type": "text/plain" });
    s.end("no CORS header here");
});
const listen = (srv) => new Promise((r) => srv.listen(0, "127.0.0.1", () => r(srv.address().port)));
const mainPort = await listen(main);
const otherPort = await listen(other);
const closedPort = await new Promise((r) => {
    const t = net.createServer();
    t.listen(0, "127.0.0.1", () => {
        const p = t.address().port;
        t.close(() => r(p));
    });
});
const out = [];
const say = (k, v) => {
    out.push(`${k}=${v}`);
    console.log(`${k}=${v}`);
};
const b = await launch(browser, { width: 900, height: 700 });
let failed = null;
let page = null;
try {
    // The page's own functions for the module: what `page_note` gets is counted.
    const init = "window.notes = []; window.siqImports = { env: { page_note: (n) => (window.notes.push(Number(n)), 7n) } };";
    const p = (page = await b.open(`http://127.0.0.1:${mainPort}/app5.html?arg=${otherPort}&arg=${closedPort}`, init));
    await p.until("document.querySelector('#done')?.textContent === '1'", 30000);
    say("handles", await p.eval("document.querySelector('#handles').textContent"));
    say("live_handles_small", await p.eval("siq.handles() < 20"));
    say("stream", await p.eval("document.querySelector('#stream').textContent"));
    for (const l of (await p.eval("document.querySelector('#http').textContent")).split(";")) say("http", l);
    // The page calls the module and the module calls the page.
    const r = await p.eval("String(siq.call('double', 21))");
    say("export", `${r} ${await p.eval("document.querySelector('#exported').textContent")} notes ${await p.eval("JSON.stringify(window.notes)")}`);
    say("exports_listed", await p.eval("Object.keys(siq.exports).includes('double')"));
    // Real input: a click on the button and keys in the input.
    await p.click("#bump");
    await p.click("#bump");
    await p.until("document.querySelector('#clicks').textContent === '2'");
    say("clicks", await p.eval("document.querySelector('#clicks').textContent"));
    await p.click("#name");
    await p.type("hi!");
    await p.until("document.querySelector('#echo').textContent === 'typed hi!'");
    say("typed", await p.eval("document.querySelector('#echo').textContent"));
    // Changes of the page that the module watches arrive in order, after the code that made them.
    await p.eval("(() => { const m = document.querySelector('#muts'); m.setAttribute('data-a', '1'); const s = document.createElement('span'); m.appendChild(s); s.remove(); m.textContent = 'x'; })()");
    await p.until("document.querySelector('#mutlog').textContent.split(';').length >= 4");
    say("mutations", await p.eval("document.querySelector('#mutlog').textContent"));
    // What a screen reader would find, and a picture.
    const ax = await p.ax();
    say("ax_button", ax.some((l) => l === 'button "bump"'));
    say("ax_textbox", ax.some((l) => l.startsWith("textbox")));
    say("screenshot_bytes_over_2000", (await p.screenshot()).length > 2000);
    say("status", await p.eval("siq.status"));
    say("console_errors", JSON.stringify(p.console.filter((c) => c.type === "error" || c.type === "exception").map((c) => c.text).filter((t) => !/Failed to load resource|CORS|ERR_CONNECTION_REFUSED|net::/.test(t))));
} catch (e) {
    failed = e;
    console.log("FAILED " + (e && e.stack ? e.stack : e));
    if (page) {
        console.log("page: " + (await page.eval("document.body.innerText").catch((x) => String(x))));
        console.log("console: " + JSON.stringify(page.console));
    }
} finally {
    for (const s of hung) s.destroy();
    await b.close();
    main.close();
    other.close();
}
process.exit(failed ? 1 : 0);
