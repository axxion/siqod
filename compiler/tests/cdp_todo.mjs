// The to-do example (`examples/todo_web`) on a real browser, driven through the debugging protocol: node cdp_todo.mjs BROWSER SERVER_EXE DIST_DIR
// The server is the example's own, built by `siq build`; the page is the example's own. Real key presses and clicks add, toggle and remove items, the list survives a reload (it
// lives on the server), and the accessibility tree has the controls by name. Prints `name=value` lines that the Rust test checks.
import { spawn } from "node:child_process";
import { launch } from "./cdp.mjs";

const [, , browser, server, dist] = process.argv;
const srv = spawn(server, ["0", dist], { stdio: ["ignore", "pipe", "inherit"] });
const port = await new Promise((resolve, reject) => {
    let buf = "";
    srv.stdout.on("data", (d) => {
        buf += d;
        const m = /listening on http:\/\/127\.0\.0\.1:(\d+)/.exec(buf);
        if (m) resolve(Number(m[1]));
    });
    srv.on("exit", () => reject(new Error("the server ended: " + buf)));
});
const say = (k, v) => console.log(`${k}=${v}`);
const b = await launch(browser, { width: 700, height: 600 });
let failed = null;
let page = null;
try {
    page = await b.open(`http://127.0.0.1:${port}/`);
    const p = page;
    const items = () => p.eval("Array.from(document.querySelectorAll('#list li')).map((li) => li.className + ':' + li.querySelector('span').textContent).join(',')");
    await p.until("document.querySelector('#status')?.textContent === '0 items'");
    say("start", await p.eval("document.querySelector('#status').textContent"));
    for (const word of ["milk", "tea", "eggs"]) {
        await p.click("#title");
        await p.type(word);
        await p.press("Enter");
        await p.until(`Array.from(document.querySelectorAll('#list li span')).some((s) => s.textContent === '${word}')`);
    }
    say("added", await items());
    say("status", await p.eval("document.querySelector('#status').textContent"));
    say("input_cleared", await p.eval("document.querySelector('#title').value === ''"));
    // A click on the second item's label marks it done; the first item's remove button removes it.
    await p.click("#list li:nth-child(2) span");
    await p.until("document.querySelector('#list li:nth-child(2)').className === 'done'");
    say("toggled", await items());
    await p.click("#list li:nth-child(1) button");
    await p.until("document.querySelectorAll('#list li').length === 2");
    say("removed", await items());
    // The add button works as well as Enter; an empty title adds nothing.
    await p.click("#add");
    await p.click("#title");
    await p.type("bread");
    await p.click("#add");
    await p.until("document.querySelectorAll('#list li').length === 3");
    say("add_button", await items());
    // The list is on the server: a new page sees it.
    await p.eval("location.reload()");
    await p.until("document.querySelectorAll('#list li').length === 3");
    say("reloaded", await items());
    const ax = await p.ax();
    say("ax_textbox", ax.some((l) => l === 'textbox "new item"'));
    say("ax_add", ax.some((l) => l === 'button "add"'));
    say("ax_remove", ax.some((l) => l === 'button "remove tea"'));
    say("ax_status", ax.some((l) => l.startsWith("status ")));
    say("screenshot_bytes_over_2000", (await p.screenshot()).length > 2000);
    say("handles_small", await p.eval("siq.handles() < 20"));
    say("console_errors", JSON.stringify(p.console.filter((c) => c.type === "error" || c.type === "exception").map((c) => c.text)));
} catch (e) {
    failed = e;
    console.log("FAILED " + (e && e.stack ? e.stack : e));
    if (page) {
        console.log("page: " + (await page.eval("document.body.innerText").catch((x) => String(x))));
        console.log("console: " + JSON.stringify(page.console));
    }
} finally {
    await b.close();
    srv.kill();
}
process.exit(failed ? 1 : 0);
