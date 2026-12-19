//! The browser (5.5): `siq build --target wasm --web` writes the module, the JavaScript host (`NAME.js`) and a page
//! (`NAME.html`); `std.web` (`compiler/std/web.sq`) is the DOM, events, timers, `fetch`, local storage and canvas under
//! the effect `!web`. The tests that need a browser serve the pages from 127.0.0.1 (nothing leaves the machine) and
//! open them in a headless Chromium-family browser (Chrome, Chromium or Edge: `SIQOD_BROWSER=path` names one, an empty
//! value turns the tests off), reading the document after its scripts ran (`--dump-dom`); they are skipped when none
//! exists. What they hold the browser to:
//!   - programs of the test corpus print in the page what the interpreter prints (and trap with status 101);
//!   - the counter example counts clicks and timer ticks, and `services` shows storage, `fetch`, history, timers and key
//!     events;
//!   - the golden scenes of `gfx` on canvases are the golden pictures, byte for byte (the CRC-32 of the canvas pixels as
//!     the page reads them back is the one in `tests/gfx/expected.txt`).

mod common;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The browser to drive, if there is one.
fn browser() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("SIQOD_BROWSER") {
        return if p.is_empty() { None } else { Some(p.into()) };
    }
    let fixed = [
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
    ];
    for c in fixed {
        if Path::new(c).exists() {
            return Some(c.into());
        }
    }
    ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser", "microsoft-edge", "chrome"]
        .into_iter()
        .find(|n| Command::new(n).arg("--version").output().is_ok_and(|o| o.status.success()))
        .map(PathBuf::from)
}

/// Serves the files of `dir` on 127.0.0.1 (a free port); the port.
fn serve(dir: PathBuf) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let dir = dir.clone();
            std::thread::spawn(move || answer(stream, &dir));
        }
    });
    port
}

fn answer(mut stream: TcpStream, dir: &Path) {
    let mut head = vec![];
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") && head.len() < 16384 {
        match stream.read(&mut byte) {
            Ok(1) => head.push(byte[0]),
            _ => return,
        }
    }
    let line = String::from_utf8_lossy(&head).lines().next().unwrap_or("").to_string();
    let target = line.split(' ').nth(1).unwrap_or("/");
    let path = target.split(['?', '#']).next().unwrap_or("/").trim_start_matches('/');
    // The page's own time passes only while the server answers (`--virtual-time-budget`): `tick` is a slow answer.
    if path == "tick" {
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    let file = dir.join(path);
    let body = if path.contains("..") { None } else { std::fs::read(&file).ok() };
    let kind = match file.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("wasm") => "application/wasm",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    };
    let _ = match body {
        Some(b) => {
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", b.len());
            stream.write_all(&b)
        }
        None => write!(stream, "HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nnot found"),
    };
}

/// The document of `url` after its scripts ran, `budget` ms of the page's own time later.
fn visit(browser: &Path, url: &str, budget: u32) -> String {
    visit_with(browser, url, budget, &[])
}

/// `visit` with more switches for the browser (a `budget` of 0: real time, the page ends the visit itself by holding its `load` event until it is done).
fn visit_with(browser: &Path, url: &str, budget: u32, extra: &[&str]) -> String {
    // One browser at a time in this process, however many tests run at once: several headless browsers starting together on a loaded
    // machine lose their pages (a browser that never answers). The lock is held for the run of the browser only (the pages are built
    // and served meanwhile). A poisoned lock (another test failed while holding it) is still a lock.
    static ONE_BROWSER: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE_BROWSER.lock().unwrap_or_else(|e| e.into_inner());
    // A browser that does not start (it never answers: no page, killed at the limit) is started once more, with a profile
    // directory of its own again; what the page then holds is for the assertions of the test, which are never repeated.
    let mut out = common::Out { status: common::TIMED_OUT, stdout: String::new(), stderr: String::new() };
    for _attempt in 0..2 {
        let profile = common::scratch("web-profile");
        let mut cmd = Command::new(browser);
        cmd.args(["--headless=new", "--disable-gpu", "--no-sandbox", "--no-first-run", "--no-default-browser-check", "--disable-extensions"])
            .args(["--disable-background-networking", "--disable-component-update", "--disable-sync", "--mute-audio"])
            // No keychain: on macOS Chrome may otherwise wait for a person to answer its keychain prompt.
            .args(["--use-mock-keychain", "--password-store=basic"])
            .args(extra)
            .arg(format!("--user-data-dir={}", profile.display()))
            .args(if budget > 0 { vec![format!("--virtual-time-budget={budget}")] } else { vec![] })
            .arg("--dump-dom")
            .arg(url);
        out = common::run_limited(cmd, 180);
        let _ = std::fs::remove_dir_all(&profile);
        // Started: it ended and wrote a document. Not started: killed at the limit, or ended at once with nothing.
        if out.status != common::TIMED_OUT && out.stdout.contains("</html>") {
            break;
        }
    }
    assert_ne!(out.status, common::TIMED_OUT, "{url}: the browser did not finish (twice)");
    out.stdout
}

fn unescape(s: &str) -> String {
    s.replace("&nbsp;", "\u{a0}").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&")
}

/// What is between `open` and the next `close` in `dom`.
fn between<'a>(dom: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let at = dom.find(open)? + open.len();
    let end = dom[at..].find(close)?;
    Some(&dom[at..at + end])
}

/// The text of the element `<tag id="id">` of the dumped document.
fn text_of(dom: &str, tag: &str, id: &str) -> Option<String> {
    let open = format!("<{tag} id=\"{id}\"");
    let from = dom.find(&open)?;
    let rest = &dom[from..];
    let start = rest.find('>')? + 1;
    let end = rest.find(&format!("</{tag}>"))?;
    Some(unescape(&rest[start..end]))
}

/// What the program printed to standard output and to standard error, as the page shows them (errors are the spans of
/// class `siq-err`), and the state the page ended in.
fn page_output(dom: &str) -> (String, String, String) {
    let pre = text_of_raw(dom, "pre", "siq-out").unwrap_or_default();
    let (mut out, mut err) = (String::new(), String::new());
    let mut rest = pre.as_str();
    while let Some(at) = rest.find("<span class=\"siq-err\">") {
        out.push_str(&rest[..at]);
        let inner = &rest[at + "<span class=\"siq-err\">".len()..];
        let end = inner.find("</span>").unwrap();
        err.push_str(&inner[..end]);
        rest = &inner[end + "</span>".len()..];
    }
    out.push_str(rest);
    let state = between(dom, "data-siq-status=\"", "\"").unwrap_or("").to_string();
    (unescape(&out), unescape(&err), state)
}

fn text_of_raw(dom: &str, tag: &str, id: &str) -> Option<String> {
    let open = format!("<{tag} id=\"{id}\"");
    let from = dom.find(&open)?;
    let rest = &dom[from..];
    let start = rest.find('>')? + 1;
    let end = rest.find(&format!("</{tag}>"))?;
    Some(rest[start..end].to_string())
}

/// `siq build FILE --target wasm --web -o DIR/NAME.wasm` in `from`'s directory: NAME.wasm, NAME.js and NAME.html in `dir`.
fn build_page(src_dir: &Path, file: &str, dir: &Path, name: &str, flags: &[&str]) -> common::Out {
    let out = dir.join(format!("{name}.wasm"));
    let mut args = vec!["build", file, "--target", "wasm", "--web", "-o", out.to_str().unwrap()];
    args.extend_from_slice(flags);
    common::siq_in(src_dir, &args)
}

fn example(name: &str) -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/web").join(name)).unwrap().replace("\r\n", "\n")
}

/// Files of the corpus of `tests/wasm.rs`.
fn corpus() -> Vec<PathBuf> {
    let root = common::root().join("compiler/tests");
    let mut files = vec![];
    for dir in ["lib", "heap", "opt", "opt_traps", "cli/run", "comptime"] {
        let mut here: Vec<PathBuf> = std::fs::read_dir(root.join(dir)).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "sq")).collect();
        here.sort();
        files.extend(here);
    }
    files
}

#[test]
fn web_flag_writes_the_module_the_host_and_the_page() {
    let src = common::program("hello.sq", "fn main(){\nprint(\"hello\")\n}\n");
    let site = common::scratch("web-site");
    let o = build_page(&src, "hello.sq", &site, "hello", &[]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for f in ["hello.wasm", "hello.js", "hello.html"] {
        assert!(site.join(f).exists(), "{f}: {}", o.stderr);
        assert!(o.stderr.contains(&format!("wrote {}", site.join(f).display().to_string().replace('\\', "/"))) || o.stderr.contains(f), "{}", o.stderr);
    }
    let page = std::fs::read_to_string(site.join("hello.html")).unwrap();
    assert!(page.contains("src=\"hello.js\"") && page.contains("data-wasm=\"hello.wasm\"") && page.contains("<title>hello</title>"), "{page}");
    let host = std::fs::read_to_string(site.join("hello.js")).unwrap();
    assert!(host.contains("WebAssembly.instantiate") && host.contains("poll_oneoff") && host.contains("proc_exit"));
    assert!(std::fs::read(site.join("hello.wasm")).unwrap().starts_with(&[0, 0x61, 0x73, 0x6D]));
    // Without `--web` only the module is written.
    let plain = common::siq_in(&src, &["build", "hello.sq", "--target", "wasm", "-o", site.join("plain.wasm").to_str().unwrap()]);
    assert_eq!(plain.status, 0, "{}", plain.stderr);
    assert!(site.join("plain.wasm").exists() && !site.join("plain.js").exists() && !site.join("plain.html").exists());
    // The page is for the browser's target only.
    let native = common::siq_in(&src, &["build", "hello.sq", "--web", "-o", site.join("native").to_str().unwrap()]);
    assert_ne!(native.status, 0);
    assert!(native.stderr.contains("`--web` is for `--target wasm`"), "{}", native.stderr);
    let _ = std::fs::remove_dir_all(&src);
    let _ = std::fs::remove_dir_all(&site);
}

#[test]
fn page_functions_are_for_wasm_only() {
    // `extern "host"` functions are imports of the module; nothing else can call them.
    let src = "use std.web\nfn main(){\nweb.log(\"hi\")\n}\n";
    let dir = common::program("page_only.sq", src);
    let run = common::siq_in(&dir, &["run", "page_only.sq"]);
    assert_ne!(run.status, 0);
    assert!(run.stderr.contains("runs only on `--target wasm`"), "{}", run.stderr);
    let native = common::siq_in(&dir, &["build", "page_only.sq", "-o", dir.join("page_only.bin").to_str().unwrap()]);
    assert_ne!(native.status, 0);
    assert!(native.stderr.contains("exists only on `--target wasm`"), "{}", native.stderr);
    // The effect is its own: a function that calls the page declares `!web`.
    let declared = "use std.web\nfn show() !web {\nweb.log(\"hi\")\n}\nfn main() !web {\nshow()\n}\n";
    let ok = common::siq_in(&common::program("declared.sq", declared), &["check", "declared.sq"]);
    assert_eq!(ok.status, 0, "{}", ok.stderr);
    let pure = "use std.web\npub fn show() !fs {\nweb.log(\"hi\")\n}\nfn main() !fs {\nshow()\n}\n";
    let dir2 = common::program("undeclared.sq", pure);
    let bad = common::siq_in(&dir2, &["check", "undeclared.sq"]);
    assert_ne!(bad.status, 0);
    assert!(bad.stderr.contains("E0440") && bad.stderr.contains("!web"), "{}", bad.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&dir2);
}

/// 9.531 in a page: `fn main() -> Int` ends with the value modulo 256 as its status (300 is 44), which the page host calls
/// `failed` when it is not 0, with no trap; a 0 (or 256) is `exited`. The corpus test above states the same for the
/// programs it takes, this one does not depend on which they are.
#[test]
fn main_returning_an_int_ends_a_page_with_that_status() {
    let Some(browser) = browser() else {
        eprintln!("skipped: no Chromium-family browser (SIQOD_BROWSER=path)");
        return;
    };
    let site = common::scratch("web-main-int");
    let port = serve(site.clone());
    for (i, (value, status)) in [("300", 44), ("-1", 255), ("256", 0)].into_iter().enumerate() {
        let src = format!("fn main() -> Int {{\n    print(\"ran\")\n    {value}\n}}\n");
        let dir = common::program("main_int.sq", &src);
        let stem = format!("main_int_{i}");
        let built = build_page(&dir, "main_int.sq", &site, &stem, &[]);
        assert_eq!(built.status, 0, "{}", built.stderr);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::write(site.join(format!("{stem}_d.html")), drive(&stem, "")).unwrap();
        let dom = visit(&browser, &format!("http://127.0.0.1:{port}/{stem}_d.html"), 20000);
        let (out, err, state) = page_output(&dom);
        assert_eq!((out.as_str(), err.as_str()), ("ran\n", ""), "main returning {value}");
        if status == 0 {
            assert_eq!(state, "exited", "main returning {value}");
        } else {
            assert!(state == "failed" && dom.contains(&format!("failed with status {status}")), "main returning {value}: state {state}");
        }
    }
    let _ = std::fs::remove_dir_all(&site);
}

/// Names of the corpus that print in a page what the interpreter prints. One in `STRIDE` runs, `SIQOD_WEB_ALL=1` runs all.
const STRIDE: usize = 6;

#[test]
fn programs_print_in_a_browser_what_the_interpreter_prints() {
    let Some(browser) = browser() else {
        eprintln!("skipped: no Chromium-family browser (SIQOD_BROWSER=path)");
        return;
    };
    let all = std::env::var("SIQOD_WEB_ALL").is_ok();
    let site = common::scratch("web-corpus");
    let port = serve(site.clone());
    // Programs with no business in a page: they read what the page does not have (environment, arguments) or wait on the clock.
    let skip = |name: &str| ["env", "args", "time", "sleep", "clock", "rand", "stdin"].iter().any(|w| name.contains(w));
    let mut chosen: Vec<(String, String, PathBuf)> = vec![];
    for (i, path) in corpus().into_iter().enumerate() {
        let file = path.file_name().unwrap().to_string_lossy().into_owned();
        let stem = path.parent().unwrap().file_name().unwrap().to_string_lossy().to_string() + "_" + file.trim_end_matches(".sq");
        if skip(&file) || !(all || i % STRIDE == 0) {
            continue;
        }
        chosen.push((file, stem, path));
    }
    let results = common::parallel(&chosen, |(file, stem, path)| -> Option<String> {
        let src = std::fs::read_to_string(path).unwrap();
        let dir = common::program(file, &src);
        let built = build_page(&dir, file, &site, stem, &["--check-leaks"]);
        if built.status != 0 {
            // Refused (E0218: files, sockets, C...) or not a program: not for a page.
            assert!(built.stderr.contains("E0218") || built.stderr.contains("no `fn main`") || built.stderr.contains("error["), "{file}: {}", built.stderr);
            return None;
        }
        let run = common::siq_in(&dir, &["run", file]);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::write(site.join(format!("{stem}_d.html")), drive(stem, "")).unwrap();
        let dom = visit(&browser, &format!("http://127.0.0.1:{port}/{stem}_d.html"), 20000);
        let (out, err, state) = page_output(&dom);
        let want = run.stdout.clone();
        let problem = if run.status == 0 {
            (out != want || state != "exited").then(|| format!("state {state}\n--- want\n{want}--- got\n{out}--- stderr\n{err}"))
        } else if run.stderr.contains("stack overflow") {
            (state == "exited").then(|| "the interpreter overflowed its stack and the page did not".to_string())
        } else if src.lines().any(|l| l.starts_with("fn main(") && l.contains("-> Int")) && common::trap_message(&run.stderr).is_empty() {
            // `fn main() -> Int` (9.531): the value modulo 256 is the status; a page host calls a non-zero status `failed`
            // and says it (`failed with status N`), with no message of a trap.
            let ok = (1..256).contains(&run.status) && state == "failed" && want == out && err.is_empty() && dom.contains(&format!("failed with status {}", run.status));
            (!ok).then(|| format!("state {state}, main returned status {}\n--- want\n{want}--- got\n{out}--- stderr\n{err}", run.status))
        } else {
            let msg = common::trap_message(&run.stderr);
            // A trap ends the program with status 101 and the runtime's message on standard error; what printed before stays.
            let ok = state == "failed" && want.starts_with(&out) && err.starts_with("error: ") && dom.contains("failed with status 101");
            (!ok).then(|| format!("state {state}, interpreter trap {msg:?}\n--- want\n{want}--- got\n{out}--- stderr\n{err}"))
        };
        Some(problem.map_or(String::new(), |p| format!("{file}: {p}")))
    });
    let ran = results.iter().flatten().count();
    let failures: Vec<&String> = results.iter().flatten().filter(|r| !r.is_empty()).collect();
    assert!(failures.is_empty(), "{} of {ran} differ:\n{}", failures.len(), failures.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("\n"));
    assert!(ran >= if all { 100 } else { 10 }, "{ran} programs ran in the browser");
    let _ = std::fs::remove_dir_all(&site);
}

/// A page of the test that loads the generated host, waits for the end of `main` and runs `script` (which writes into
/// `#result`).
fn drive(name: &str, script: &str) -> String {
    drive_with(name, "", script)
}

/// `drive` with `pre` run before the host starts (a page that replaces `requestAnimationFrame` by one the test pumps).
fn drive_with(name: &str, pre: &str, script: &str) -> String {
    format!(
        "<!doctype html>\n<html><head><meta charset=\"utf-8\"><title>drive</title></head><body>\n<main id=\"app\"></main><pre id=\"siq-out\"></pre><p id=\"siq-status\">loading</p><pre id=\"result\"></pre>\n<script>{pre}</script>\n<script src=\"{name}.js\" data-wasm=\"{name}.wasm\"></script>\n<script>\nconst sleep = (ms) => new Promise((r) => setTimeout(r, ms));\nconst $ = (id) => document.getElementById(id);\n(async () => {{\n// The host runs in a worker or waits for answers: time in the page passes only while the server answers.\nfor (let i = 0; siq.status === 'running' && i < 4000; i++) await fetch('tick?' + i);\n{script}\n}})().catch((e) => ($(\"result\").textContent = \"script failed: \" + e));\n</script></body></html>\n"
    )
}

/// `drive_with` for a program that does not end by itself (its tasks wait for what the script does): the script starts at once.
fn drive_raw(name: &str, pre: &str, script: &str) -> String {
    drive_with(name, pre, script).replace("for (let i = 0; siq.status === 'running' && i < 4000; i++) await fetch('tick?' + i);\n", "")
}

#[test]
fn the_counter_example_counts_clicks_and_timer_ticks() {
    let Some(browser) = browser() else {
        eprintln!("skipped: no Chromium-family browser (SIQOD_BROWSER=path)");
        return;
    };
    let site = common::scratch("web-counter");
    let dir = common::program("counter.sq", &example("counter.sq"));
    let built = build_page(&dir, "counter.sq", &site, "counter", &[]);
    assert_eq!(built.status, 0, "{}", built.stderr);
    std::fs::write(
        site.join("drive.html"),
        drive(
            "counter",
            "const log = [$('count').textContent];\nfor (let i = 0; i < 3; i++) $('inc').click();\nlog.push($('count').textContent);\nawait sleep(300);\nlog.push($('ticks').textContent.startsWith('ticks ') && Number($('ticks').textContent.slice(6)) > 2);\nlog.push(siq.status);\n$('result').textContent = log.join(';');",
        ),
    )
    .unwrap();
    let port = serve(site.clone());
    let dom = visit(&browser, &format!("http://127.0.0.1:{port}/drive.html"), 10000);
    assert_eq!(text_of(&dom, "pre", "result").as_deref(), Some("0;3;true;exited"), "{dom}");
    // The page also shows the page's own start: a program that does nothing visible ended with status 0.
    assert!(text_of(&dom, "p", "siq-status").unwrap().starts_with("exited with status 0"), "{dom}");
    let _ = std::fs::remove_dir_all(&site);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Input and timing for games (5.9c, `tests/web/input.sq`): keys on the window and the document, the place of a pointer in the
/// pixels of a canvas the page scales to twice its size, touches with their numbers, the wheel, a frame loop that stops itself.
#[test]
fn games_get_keys_places_touches_wheel_and_frames() {
    let Some(browser) = browser() else {
        eprintln!("skipped: no Chromium-family browser (SIQOD_BROWSER=path)");
        return;
    };
    let site = common::scratch("web-input");
    let dir = common::program("input.sq", &example("input.sq"));
    let built = build_page(&dir, "input.sq", &site, "input", &[]);
    assert_eq!(built.status, 0, "{}", built.stderr);
    let script = "const cv = $('cv');\n\
        const until = async (f) => { for (let i = 0; i < 400; i++) { if (f()) return true; await fetch('tick?' + i); } return false; };\n\
        const pump = (ms) => window.pumpFrame(ms);\n\
        await until(() => $('log').textContent.includes('ready'));\n\
        pump(16); pump(17); pump(500); pump(33); pump(16); pump(16);\n\
        window.dispatchEvent(new KeyboardEvent('keydown', { key: 'a', code: 'KeyA', repeat: true, shiftKey: true }));\n\
        document.dispatchEvent(new KeyboardEvent('keyup', { key: 'b', bubbles: true }));\n\
        const r = cv.getBoundingClientRect();\n\
        cv.dispatchEvent(new PointerEvent('pointerdown', { clientX: r.left + 100, clientY: r.top + 50, button: 2, pointerId: 7, bubbles: true }));\n\
        cv.dispatchEvent(new WheelEvent('wheel', { deltaX: 1.5, deltaY: -40, cancelable: true }));\n\
        const t = (id, x, y) => new Touch({ identifier: id, target: cv, clientX: r.left + x, clientY: r.top + y });\n\
        cv.dispatchEvent(new TouchEvent('touchstart', { touches: [t(3, 40, 20), t(5, 120, 60)], changedTouches: [t(5, 120, 60)], bubbles: true }));\n\
        await until(() => $('log').textContent.includes('touches'));\n\
        $('result').textContent = $('log').textContent + siq.status;";
    let queue = "const q = []; let now = 1000; window.requestAnimationFrame = (f) => { q.push(f); return q.length; }; window.cancelAnimationFrame = () => {}; window.pumpFrame = (ms) => { now += ms; for (const f of q.splice(0)) f(now); };";
    std::fs::write(site.join("drive.html"), drive_with("input", queue, script)).unwrap();
    let port = serve(site.clone());
    let dom = visit(&browser, &format!("http://127.0.0.1:{port}/drive.html"), 30000);
    let log = text_of(&dom, "pre", "result").unwrap_or_default();
    let want = [
        "key a KeyA repeat true shift true",
        "document keyup b",
        // The canvas is 200 by 100 pixels shown at 400 by 200: the middle of it is (100, 50) in its own pixels.
        "down 50.0 25.0 button 2 pointer 7 kind pointerdown",
        "wheel 1.5 -40.0",
        "touches 2 3:20.0,10.0 5:60.0,30.0 changed 1 first 60.0",
    ];
    for line in want {
        assert!(log.contains(line), "missing {line:?} in\n{log}\n{dom}");
    }
    // The frames the test pumps (the page's `requestAnimationFrame` is a queue): the first has no time before it, a long pause is cut
    // to a quarter of a second, and the loop that cleared itself in frame 4 gets no frame 5.
    for line in ["frame 1 dt 0.000 time 1016", "frame 2 dt 0.017 time 1033", "frame 3 dt 0.250 time 1533", "frame 4 dt 0.033 time 1566"] {
        assert!(log.contains(line), "missing {line:?} in\n{log}");
    }
    assert!(!log.contains("frame 5"), "{log}");
    assert!(log.contains("ratio ok true window ok true fullscreen false locked false"), "{log}");
    assert!(log.contains("ready") && log.trim_end().ends_with("exited"), "{log}");
    let _ = std::fs::remove_dir_all(&site);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The scheduler of `std.task` as a guest of the page's loop (5.5d): `main` waits for a timer and a channel while the
/// page answers clicks, and the page, not a thread of the program, runs the tasks when a timer or event calls the module's
/// `host_drive`. In a browser, and, with a loop written for node, through the module's two exports alone.
#[test]
fn tasks_are_driven_by_the_pages_event_loop() {
    let site = common::scratch("web-tasks");
    let dir = common::program("tasks.sq", &example("tasks.sq"));
    let built = build_page(&dir, "tasks.sq", &site, "tasks", &[]);
    assert_eq!(built.status, 0, "{}", built.stderr);
    // A task body of type `||->()` that waits makes the page's handlers frames too: the build says so.
    let bad = example("tasks.sq").replace("-> Int !async {\n    for i", "!async {\n    for i").replace("    ch.close()\n    3\n}", "    ch.close()\n}");
    let bad_dir = common::program("bad_tasks.sq", &bad);
    let refused = build_page(&bad_dir, "bad_tasks.sq", &site, "bad_tasks", &[]);
    assert_ne!(refused.status, 0);
    assert!(refused.stderr.contains("`web.event` is exported with `@export(host)` but waits"), "{}", refused.stderr);
    let _ = std::fs::remove_dir_all(&bad_dir);
    if Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success()) {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/web_drive.mjs");
        let out = common::run_limited(
            {
                let mut c = Command::new("node");
                c.arg("--no-warnings").arg(script).arg(site.join("tasks.wasm"));
                c
            },
            120,
        );
        assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
        let line = out.stdout.lines().last().unwrap_or("");
        // What the program wrote, in order: the clicks and the ticks may interleave, each in its own order.
        let written: Vec<&str> = line.split("\"written\":[").nth(1).and_then(|r| r.split("],").next()).unwrap_or("").split("\",\"").map(|s| s.trim_matches('"')).collect();
        let ticks: Vec<&&str> = written.iter().filter(|w| w.starts_with("tick")).collect();
        assert_eq!(ticks, [&"tick 1 of 3, total 1", &"tick 2 of 3, total 3", &"tick 3 of 3, total 6"], "{line}");
        let clicks: Vec<&&str> = written.iter().filter(|w| w.len() == 1 && w.chars().all(|c| c.is_ascii_digit())).collect();
        assert_eq!(clicks, [&"0", &"1", &"2", &"3"], "{line}");
        assert_eq!(written.last(), Some(&"main saw 6 after 3 clicks"), "{line}");
        assert!(line.contains("\"drives\":true") && line.contains("\"otherWork\":3"), "{line}");
    } else {
        eprintln!("node part skipped: no node on the path");
    }
    if let Some(browser) = browser() {
        std::fs::write(
            site.join("drive.html"),
            drive(
                "tasks",
                "const log = [];\nfor (let i = 0; i < 3; i++) $('inc').click();\nlog.push($('clicks').textContent);\nfor (let i = 0; i < 400 && !$('out').textContent.startsWith('main saw'); i++) await sleep(20);\nlog.push($('out').textContent);\nlog.push(siq.status);\n$('result').textContent = log.join(';');",
            ),
        )
        .unwrap();
        let port = serve(site.clone());
        let dom = visit(&browser, &format!("http://127.0.0.1:{port}/drive.html"), 10000);
        assert_eq!(text_of(&dom, "pre", "result").as_deref(), Some("3;main saw 6 after 3 clicks;exited"), "{dom}");
    } else {
        eprintln!("browser part skipped: no Chromium-family browser (SIQOD_BROWSER=path)");
    }
    let _ = std::fs::remove_dir_all(&site);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn storage_fetch_history_timers_and_keys_work_in_a_page() {
    let Some(browser) = browser() else {
        eprintln!("skipped: no Chromium-family browser (SIQOD_BROWSER=path)");
        return;
    };
    let site = common::scratch("web-services");
    let dir = common::program("services.sq", &example("services.sq"));
    let built = build_page(&dir, "services.sq", &site, "services", &[]);
    assert_eq!(built.status, 0, "{}", built.stderr);
    std::fs::write(site.join("data.txt"), "from the server\n").unwrap();
    std::fs::write(
        site.join("drive.html"),
        drive(
            "services",
            "await sleep(400);\nconst ev = new KeyboardEvent('keydown', { key: 'a', ctrlKey: true, cancelable: true });\n$('box').dispatchEvent(ev);\nconst ids = ['stored', 'missing', 'removed', 'where', 'later', 'fetched', 'not_found', 'value', 'key'];\n$('result').textContent = ids.map((i) => i + '=' + ($(i) ? $(i).textContent : '-')).join('\\n') + '\\ntitle=' + document.title + '\\nprevented=' + ev.defaultPrevented + '\\nstatus=' + siq.status;",
        ),
    )
    .unwrap();
    let port = serve(site.clone());
    let dom = visit(&browser, &format!("http://127.0.0.1:{port}/drive.html"), 10000);
    let result = text_of(&dom, "pre", "result").unwrap_or_default();
    let want = [
        "stored=kept",
        "missing=false",
        "removed=false",
        &format!("where=http://127.0.0.1:{port}/drive.html?moved=1"),
        "later=timer fired",
        "fetched=200 from the server",
        "not_found=404",
        "value=typed",
        "key=a 1 keydown",
        "title=services",
        "prevented=true",
        "status=exited",
    ]
    .join("\n");
    assert_eq!(result, want, "{dom}");
    let _ = std::fs::remove_dir_all(&site);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn gfx_scenes_on_canvases_are_the_golden_pictures() {
    let Some(browser) = browser() else {
        eprintln!("skipped: no Chromium-family browser (SIQOD_BROWSER=path)");
        return;
    };
    // The package of the golden scenes, with the canvas example as its `main`.
    let pkg = common::scratch("web-canvas-pkg");
    copy(&common::root().join("compiler/tests/gfx"), &pkg);
    std::fs::write(pkg.join("src/main.sq"), example("canvas.sq")).unwrap();
    let manifest = std::fs::read_to_string(pkg.join("siq.toml")).unwrap().replace("allow = [\"io\", \"fs\", \"env\"]", "allow = [\"io\", \"fs\", \"env\", \"web\"]");
    std::fs::write(pkg.join("siq.toml"), manifest).unwrap();
    let site = common::scratch("web-canvas");
    let built = build_page(&pkg, ".", &site, "scenes", &[]);
    assert_eq!(built.status, 0, "{}", built.stderr);
    let expected = std::fs::read_to_string(common::root().join("compiler/tests/gfx/expected.txt")).unwrap().replace("\r\n", "\n");
    let names: Vec<&str> = expected.lines().filter(|l| !l.contains('/')).map(|l| l.split(' ').next().unwrap()).collect();
    assert!(names.len() > 20, "{names:?}");
    // Every scene whose CRC the page reads back must be the reference's.
    let crc = "function crc32(b) { let c, crc = ~0; for (let i = 0; i < b.length; i++) { c = (crc ^ b[i]) & 255; for (let k = 0; k < 8; k++) c = c & 1 ? (c >>> 1) ^ 0xEDB88320 : c >>> 1; crc = (crc >>> 8) ^ c; } return (~crc) >>> 0; }";
    let script = format!(
        "{crc}\nconst lines = [];\nfor (const c of document.querySelectorAll('canvas')) {{ const d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data; lines.push(c.id.slice(2) + ' ' + c.width + 'x' + c.height + ' ' + crc32(d)); }}\n$('result').textContent = lines.join('\\n') + '\\n' + siq.status;"
    );
    std::fs::write(site.join("drive.html"), drive("scenes", &script)).unwrap();
    let port = serve(site.clone());
    let picked = ["rect_aligned", "circle", "gear", "grad_radial", "clip_star", "fmt_rgb565_dither"];
    let query: String = picked.iter().map(|n| format!("arg={n}")).collect::<Vec<_>>().join("&");
    let dom = visit(&browser, &format!("http://127.0.0.1:{port}/drive.html?{query}"), 20000);
    let result = text_of(&dom, "pre", "result").unwrap_or_default();
    let got: Vec<&str> = result.lines().collect();
    let want: Vec<&str> = picked.iter().map(|n| expected.lines().find(|l| l.starts_with(&format!("{n} "))).unwrap()).collect();
    assert_eq!(&got[..got.len() - 1], &want[..], "{dom}");
    assert_eq!(got.last(), Some(&"exited"));
    let (out, _, _) = page_output(&dom);
    assert_eq!(out, format!("{} scenes\n", picked.len()));
    let _ = std::fs::remove_dir_all(&site);
    let _ = std::fs::remove_dir_all(&pkg);
}

/// `examples/snake`, a game written for the page (5.5, 5.6): it loads without errors, draws its title screen, starts on
/// Space, and the head moves, turns when a key is pressed, and a pause shows the overlay.
#[test]
fn the_snake_example_draws_and_answers_keys() {
    let Some(browser) = browser() else {
        eprintln!("skipped: no Chromium-family browser (SIQOD_BROWSER=path)");
        return;
    };
    let pkg = common::scratch("web-snake-pkg");
    copy(&common::root().join("examples/snake"), &pkg);
    let site = common::scratch("web-snake");
    let built = build_page(&pkg, ".", &site, "snake", &[]);
    assert_eq!(built.status, 0, "{}", built.stderr);
    // The head is the one cell of its colour (the overlay of the title and the pause hides it); the time of the page
    // passes while the server answers `tick`.
    let script = "const ctx = $('game').getContext('2d');\n\
        const head = () => { const d = ctx.getImageData(0, 0, 640, 480).data; for (let i = 0; i < d.length; i += 4) if (d[i] == 190 && d[i + 1] == 255 && d[i + 2] == 120) { const p = i / 4; return [Math.floor((p % 640) / 20), Math.floor(p / 640 / 20)]; } return null; };\n\
        const lit = () => { const d = ctx.getImageData(0, 0, 640, 480).data; let n = 0; for (let i = 0; i < d.length; i += 4) if (d[i] > 100) n++; return n; };\n\
        const until = async (f) => { for (let i = 0; i < 600; i++) { if (f()) return true; await fetch('tick?' + i); } return false; };\n\
        const key = (k) => document.body.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true }));\n\
        const log = [];\n\
        log.push('title=' + await until(() => lit() > 1000));\n\
        key(' ');\n\
        log.push('start=' + await until(() => head() !== null));\n\
        log.push('right=' + await until(() => head() && head()[0] > 17 && head()[1] == 12));\n\
        key('ArrowDown');\n\
        log.push('down=' + await until(() => head() && head()[1] > 12));\n\
        key('p');\n\
        log.push('paused=' + await until(() => head() === null));\n\
        log.push(siq.status);\n\
        $('result').textContent = log.join(';');";
    std::fs::write(site.join("drive.html"), drive("snake", script)).unwrap();
    let port = serve(site.clone());
    let dom = visit(&browser, &format!("http://127.0.0.1:{port}/drive.html"), 30000);
    assert_eq!(text_of(&dom, "pre", "result").as_deref(), Some("title=true;start=true;right=true;down=true;paused=true;exited"), "{dom}");
    // The same game with a pad (5.9b2): A starts, the d-pad turns, Start pauses.
    let pad = "const ctx = $('game').getContext('2d');
        const head = () => { const d = ctx.getImageData(0, 0, 640, 480).data; for (let i = 0; i < d.length; i += 4) if (d[i] == 190 && d[i + 1] == 255 && d[i + 2] == 120) { const p = i / 4; return [Math.floor((p % 640) / 20), Math.floor(p / 640 / 20)]; } return null; };
        const lit = () => { const d = ctx.getImageData(0, 0, 640, 480).data; let n = 0; for (let i = 0; i < d.length; i += 4) if (d[i] > 100) n++; return n; };
        const until = async (f) => { for (let i = 0; i < 600; i++) { if (f()) return true; await fetch('tick?' + i); } return false; };
        const mk = window.__mk;
        const press = (g, i, v) => { g.buttons[i] = { pressed: v > 0.5, value: v }; };
        const log = [];
        const g0 = mk();
        window.__pads[0] = g0;
        log.push('title=' + await until(() => lit() > 1000));
        press(g0, 0, 1);
        log.push('start=' + await until(() => head() && head()[0] > 17 && head()[1] == 12));
        press(g0, 0, 0);
        press(g0, 13, 1);
        log.push('down=' + await until(() => head() && head()[1] > 12));
        press(g0, 13, 0);
        press(g0, 9, 1);
        log.push('paused=' + await until(() => head() === null));
        log.push(siq.status);
        $('result').textContent = log.join(';');";
    std::fs::write(site.join("drive_pad.html"), drive_with("snake", &format!("{PAD_PRE}{TIMER_FRAMES}"), pad)).unwrap();
    let dom = visit(&browser, &format!("http://127.0.0.1:{port}/drive_pad.html"), 30000);
    assert_eq!(text_of(&dom, "pre", "result").as_deref(), Some("title=true;start=true;down=true;paused=true;exited"), "{dom}");
    let _ = std::fs::remove_dir_all(&site);
    let _ = std::fs::remove_dir_all(&pkg);
}

/// `examples/breakout`, the second game for the page: the rules (`src/game.sq`) pass their own tests, and in the browser the title
/// waits for Space, a touch pointer steers the paddle in the pixels of the (scaled) canvas, the arrow keys move it, a launched ball
/// breaks bricks (the canvas keeps the state in `data-state`), and `p` pauses and resumes.
#[test]
fn the_breakout_example_plays_in_a_browser() {
    let Some(browser) = browser() else {
        eprintln!("skipped: no Chromium-family browser (SIQOD_BROWSER=path)");
        return;
    };
    let pkg = common::scratch("web-breakout-pkg");
    copy(&common::root().join("examples/breakout"), &pkg);
    let rules = common::siq_in(&pkg, &["test", "src/game.sq"]);
    assert_eq!(rules.status, 0, "{}{}", rules.stdout, rules.stderr);
    assert!(rules.stdout.contains(" passed, 0 failed"), "{}", rules.stdout);
    let site = common::scratch("web-breakout");
    let built = build_page(&pkg, ".", &site, "breakout", &[]);
    assert_eq!(built.status, 0, "{}", built.stderr);
    let script = "const cv = $('game');\n\
        const state = () => cv.getAttribute('data-state') || '';\n\
        const num = (name) => { const m = state().match(new RegExp(name + ' (-?\\\\d+)')); return m ? Number(m[1]) : -1; };\n\
        const until = async (f) => { for (let i = 0; i < 800; i++) { if (f()) return true; await fetch('tick?' + i); } return false; };\n\
        const key = (type, k) => window.dispatchEvent(new KeyboardEvent(type, { key: k, cancelable: true }));\n\
        const log = [];\n\
        log.push('title=' + await until(() => state().startsWith('Title')));\n\
        key('keydown', ' ');\n\
        log.push('serve=' + await until(() => state().startsWith('Serve')));\n\
        const r = cv.getBoundingClientRect();\n\
        cv.dispatchEvent(new PointerEvent('pointermove', { clientX: r.left + r.width * 0.25, clientY: r.top + 50, pointerType: 'touch', pointerId: 4 }));\n\
        log.push('touch=' + await until(() => Math.abs(num('paddle') - 160) <= 2));\n\
        key('keydown', 'ArrowRight');\n\
        log.push('right=' + await until(() => num('paddle') > 260));\n\
        key('keyup', 'ArrowRight');\n\
        key('keydown', ' ');\n\
        log.push('play=' + await until(() => state().startsWith('Play')));\n\
        log.push('score=' + await until(() => num('score') > 0 && num('bricks') < 50));\n\
        key('keydown', 'p');\n\
        log.push('paused=' + await until(() => state().startsWith('Paused')));\n\
        key('keydown', 'p');\n\
        log.push('resumed=' + await until(() => state().startsWith('Play') || state().startsWith('Serve')));\n\
        log.push(siq.status);\n\
        $('result').textContent = log.join(';');";
    std::fs::write(site.join("drive.html"), drive("breakout", script)).unwrap();
    let port = serve(site.clone());
    let dom = visit(&browser, &format!("http://127.0.0.1:{port}/drive.html"), 60000);
    assert_eq!(text_of(&dom, "pre", "result").as_deref(), Some("title=true;serve=true;touch=true;right=true;play=true;score=true;paused=true;resumed=true;exited"), "{dom}");
    // The same game with a pad (5.9b2): A serves and launches, the d-pad moves the paddle, Start pauses.
    let pad = "const cv = $('game');
        const state = () => cv.getAttribute('data-state') || '';
        const num = (name) => { const m = state().match(new RegExp(name + ' (-?\\\\d+)')); return m ? Number(m[1]) : -1; };
        const until = async (f) => { for (let i = 0; i < 800; i++) { if (f()) return true; await fetch('tick?' + i); } return false; };
        const mk = window.__mk;
        const press = (g, i, v) => { g.buttons[i] = { pressed: v > 0.5, value: v }; };
        const log = [];
        const g0 = mk();
        window.__pads[0] = g0;
        log.push('title=' + await until(() => state().startsWith('Title')));
        press(g0, 0, 1);
        log.push('serve=' + await until(() => state().startsWith('Serve')));
        press(g0, 0, 0);
        await fetch('tick?r1'); await fetch('tick?r2'); await fetch('tick?r3');
        press(g0, 15, 1);
        log.push('right=' + await until(() => num('paddle') > 260));
        press(g0, 15, 0);
        await fetch('tick?r4'); await fetch('tick?r5'); await fetch('tick?r6');
        press(g0, 0, 1);
        log.push('play=' + await until(() => state().startsWith('Play')));
        press(g0, 0, 0);
        await fetch('tick?r7'); await fetch('tick?r8'); await fetch('tick?r9');
        press(g0, 9, 1);
        log.push('paused=' + await until(() => state().startsWith('Paused')));
        log.push(siq.status);
        $('result').textContent = log.join(';');";
    std::fs::write(site.join("drive_pad.html"), drive_with("breakout", &format!("{PAD_PRE}{TIMER_FRAMES}"), pad)).unwrap();
    let dom = visit(&browser, &format!("http://127.0.0.1:{port}/drive_pad.html"), 60000);
    assert_eq!(text_of(&dom, "pre", "result").as_deref(), Some("title=true;serve=true;right=true;play=true;paused=true;exited"), "{dom}");
    let _ = std::fs::remove_dir_all(&site);
    let _ = std::fs::remove_dir_all(&pkg);
}

/// `examples/platformer`, the third game for the page (5.9c): the rules pass their own tests, and in the browser the level starts, the right
/// arrow runs (the canvas keeps the state in `data-state`), a press of Space that is let go at once still jumps, and the program is still running.
#[test]
fn the_platformer_example_plays_in_a_browser() {
    let Some(browser) = browser() else {
        eprintln!("skipped: no Chromium-family browser (SIQOD_BROWSER=path)");
        return;
    };
    let pkg = common::scratch("web-platformer-pkg");
    copy(&common::root().join("examples/platformer"), &pkg);
    let rules = common::siq_in(&pkg, &["test", "src/game.sq"]);
    assert_eq!(rules.status, 0, "{}{}", rules.stdout, rules.stderr);
    assert!(rules.stdout.contains(" passed, 0 failed"), "{}", rules.stdout);
    let site = common::scratch("web-platformer");
    let built = build_page(&pkg, ".", &site, "platformer", &[]);
    assert_eq!(built.status, 0, "{}", built.stderr);
    let script = "const cv = $('game');\n\
        const state = () => cv.getAttribute('data-state') || '';\n\
        const num = (name) => { const m = state().match(new RegExp(name + ' (-?\\\\d+)')); return m ? Number(m[1]) : -1; };\n\
        const until = async (f) => { for (let i = 0; i < 800; i++) { if (f()) return true; await fetch('tick?' + i); } return false; };\n\
        const key = (type, k) => window.dispatchEvent(new KeyboardEvent(type, { key: k, cancelable: true }));\n\
        const log = [];\n\
        log.push('start=' + await until(() => num('frame') >= 0));\n\
        const x0 = num('x');\n\
        key('keydown', 'ArrowRight');\n\
        log.push('run=' + await until(() => num('x') > x0 + 3000));\n\
        log.push('ground=' + await until(() => state().includes('ground true')));\n\
        key('keydown', ' ');\n\
        key('keyup', ' ');\n\
        log.push('jump=' + await until(() => num('jumps') >= 1));\n\
        key('keyup', 'ArrowRight');\n\
        log.push(siq.status);\n\
        $('result').textContent = log.join(';');";
    std::fs::write(site.join("drive.html"), drive("platformer", script)).unwrap();
    let port = serve(site.clone());
    let dom = visit(&browser, &format!("http://127.0.0.1:{port}/drive.html"), 60000);
    assert_eq!(text_of(&dom, "pre", "result").as_deref(), Some("start=true;run=true;ground=true;jump=true;exited"), "{dom}");
    // The same level with a pad (5.9b2): the d-pad runs, A jumps, the left stick runs back.
    let pad = "const cv = $('game');
        const state = () => cv.getAttribute('data-state') || '';
        const num = (name) => { const m = state().match(new RegExp(name + ' (-?\\\\d+)')); return m ? Number(m[1]) : -1; };
        const until = async (f) => { for (let i = 0; i < 800; i++) { if (f()) return true; await fetch('tick?' + i); } return false; };
        const mk = window.__mk;
        const press = (g, i, v) => { g.buttons[i] = { pressed: v > 0.5, value: v }; };
        const log = [];
        const g0 = mk();
        window.__pads[0] = g0;
        log.push('start=' + await until(() => num('frame') >= 0));
        const x0 = num('x');
        press(g0, 15, 1);
        log.push('run=' + await until(() => num('x') > x0 + 3000));
        press(g0, 15, 0);
        log.push('ground=' + await until(() => state().includes('ground true')));
        press(g0, 0, 1);
        log.push('jump=' + await until(() => num('jumps') >= 1));
        press(g0, 0, 0);
        log.push('landed=' + await until(() => state().includes('ground true')));
        const x1 = num('x');
        g0.axes = [-1, 0, 0, 0];
        log.push('back=' + await until(() => num('x') < x1 - 1500));
        log.push(siq.status);
        $('result').textContent = log.join(';');";
    std::fs::write(site.join("drive_pad.html"), drive_with("platformer", &format!("{PAD_PRE}{TIMER_FRAMES}"), pad)).unwrap();
    let dom = visit(&browser, &format!("http://127.0.0.1:{port}/drive_pad.html"), 60000);
    assert_eq!(text_of(&dom, "pre", "result").as_deref(), Some("start=true;run=true;ground=true;jump=true;landed=true;back=true;exited"), "{dom}");
    let _ = std::fs::remove_dir_all(&site);
    let _ = std::fs::remove_dir_all(&pkg);
}

/// The pad of a page (5.9b2, `tests/web/pad.sq`, `std.input_web`): `navigator.getGamepads` is replaced by a scripted one (no pad is at hand), and the
/// program's model of the pads follows it: a plug and an unplug are events, the buttons come in `std.input`'s numbers (A, the d-pad, back and guide),
/// the sticks and triggers are the standard layout's (the dead zone leaves 1.0 as 1.0), a pad whose mapping is not "standard" is left out, a second slot
/// is a second pad, and a rumble that the program asks for reaches the pad's `vibrationActuator`. The page's own games are played with the pad below.
#[test]
fn the_gamepad_api_feeds_the_pads_of_a_page() {
    let Some(browser) = browser() else {
        eprintln!("skipped: no Chromium-family browser (SIQOD_BROWSER=path)");
        return;
    };
    let site = common::scratch("web-pad");
    let dir = common::program("pad.sq", &example("pad.sq"));
    let built = build_page(&dir, "pad.sq", &site, "pad", &[]);
    assert_eq!(built.status, 0, "{}", built.stderr);
    let script = format!("{PAD_SCRIPT_HEAD}\n\
        log.push('ready=' + await until(() => lines().includes('ready')));\n\
        log.push('none=' + await until(() => dp().startsWith('connected 0 ')));\n\
        const g0 = mk();\n\
        window.__pads[0] = g0;\n\
        log.push('plug=' + await until(() => lines().includes('event pad 0 kind 1 button -1')));\n\
        press(g0, 0, 1); press(g0, 15, 1); press(g0, 16, 1); press(g0, 6, 1); press(g0, 8, 1);\n\
        g0.axes = [1, 0, -1, 0];\n\
        log.push('state=' + await until(() => dp() === 'connected 1 a true right true guide true back true lx 100 ly 0 rx -100 lt 100 rt 0'));\n\
        log.push('buttons=' + ['kind 3 button 0', 'kind 3 button 14', 'kind 3 button 8', 'kind 3 button 6'].every((e) => lines().includes('event pad 0 ' + e)));\n\
        press(g0, 0, 0);\n\
        log.push('release=' + await until(() => lines().includes('event pad 0 kind 4 button 0')));\n\
        window.__pads[1] = mk({{ index: 1, mapping: '' }});\n\
        for (let i = 0; i < 12; i++) await fetch('tick?' + i);\n\
        log.push('other=' + dp().startsWith('connected 1 '));\n\
        window.__pads[1] = mk({{ index: 1 }});\n\
        log.push('second=' + await until(() => lines().includes('event pad 1 kind 1 button -1') && dp().startsWith('connected 2 ')));\n\
        window.__pads[1] = null;\n\
        log.push('second_gone=' + await until(() => lines().includes('event pad 1 kind 2 button -1') && dp().startsWith('connected 1 ')));\n\
        press(g0, 2, 1);\n\
        log.push('rumble=' + await until(() => window.__rumble.length === 1));\n\
        press(g0, 1, 1);\n\
        log.push('stop=' + await until(() => window.__rumble.length === 2));\n\
        log.push('motors=' + window.__rumble.join(','));\n\
        g0.connected = false;\n\
        log.push('unplug=' + await until(() => lines().includes('event pad 0 kind 2 button -1') && dp().startsWith('connected 0 ')));\n\
        g0.connected = true;\n\
        log.push('replug=' + await until(() => lines().split('event pad 0 kind 1 button -1').length === 3));\n\
        log.push('errors=' + window.__errs.length + (window.__errs.length ? ' ' + window.__errs.join('|') : ''));\n\
        log.push(siq.status);\n\
        $('result').textContent = log.join(';');");
    std::fs::write(site.join("drive.html"), drive_with("pad", &format!("{PAD_PRE}{TIMER_FRAMES}"), &script)).unwrap();
    let port = serve(site.clone());
    let dom = visit(&browser, &format!("http://127.0.0.1:{port}/drive.html"), 60000);
    let want = "ready=true;none=true;plug=true;state=true;buttons=true;release=true;other=true;second=true;second_gone=true;rumble=true;stop=true;motors=dual-rumble:0.5:0.25,reset;unplug=true;replug=true;errors=0;exited";
    assert_eq!(text_of(&dom, "pre", "result").as_deref(), Some(want), "{dom}");
    let _ = std::fs::remove_dir_all(&site);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Pads of another layout (5.9b3, `input_web.poll_mapped`, `tests/web/pad_mapped.sq`): the scripted pad's `mapping` is empty and its id names a vendor and a product in
/// the form Chromium uses; a mapping line for them says which button is A, B and Start, which axes are the stick and the trigger. A second pad whose id no line names is left out.
#[test]
fn the_gamepad_api_reads_pads_of_other_layouts() {
    let Some(browser) = browser() else {
        eprintln!("skipped: no Chromium-family browser (SIQOD_BROWSER=path)");
        return;
    };
    let site = common::scratch("web-pad-mapped");
    let dir = common::program("pad_mapped.sq", &example("pad_mapped.sq"));
    let built = build_page(&dir, "pad_mapped.sq", &site, "pad_mapped", &[]);
    assert_eq!(built.status, 0, "{}", built.stderr);
    let script = format!("{PAD_SCRIPT_HEAD}\n\
        log.push('ready=' + await until(() => lines().includes('ready')));\n\
        log.push('none=' + await until(() => dp().startsWith('connected 0 ')));\n\
        const other = {{ mapping: '', id: 'Scripted Pad (Vendor: 054c Product: 09cc)', buttons: Array.from({{ length: 13 }}, () => ({{ pressed: false, value: 0 }})), axes: [0, 0, 0, -1] }};\n\
        const g0 = mk(other);\n\
        window.__pads[0] = g0;\n\
        log.push('plug=' + await until(() => lines().includes('event pad 0 kind 1 button -1')));\n\
        press(g0, 1, 1); press(g0, 9, 1); press(g0, 12, 1);\n\
        g0.axes = [1, 0, 0, 1];\n\
        log.push('state=' + await until(() => dp() === 'connected 1 a true b false start true up true lx 100 ly 0 lt 100'));\n\
        window.__pads[1] = mk(Object.assign({{}}, other, {{ index: 1, id: 'Another Pad (Vendor: 1234 Product: 5678)' }}));\n\
        for (let i = 0; i < 12; i++) await fetch('tick?' + i);\n\
        log.push('unmapped_left_out=' + dp().startsWith('connected 1 '));\n\
        press(g0, 1, 0);\n\
        log.push('release=' + await until(() => lines().includes('event pad 0 kind 4 button 0')));\n\
        window.__pads[0] = null;\n\
        log.push('unplug=' + await until(() => lines().includes('event pad 0 kind 2 button -1') && dp().startsWith('connected 0 ')));\n\
        log.push('errors=' + window.__errs.length + (window.__errs.length ? ' ' + window.__errs.join('|') : ''));\n\
        log.push(siq.status);\n\
        $('result').textContent = log.join(';');");
    std::fs::write(site.join("drive.html"), drive_with("pad_mapped", &format!("{PAD_PRE}{TIMER_FRAMES}"), &script)).unwrap();
    let port = serve(site.clone());
    let dom = visit(&browser, &format!("http://127.0.0.1:{port}/drive.html"), 60000);
    let want = "ready=true;none=true;plug=true;state=true;unmapped_left_out=true;release=true;unplug=true;errors=0;exited";
    assert_eq!(text_of(&dom, "pre", "result").as_deref(), Some(want), "{dom}");
    let _ = std::fs::remove_dir_all(&site);
    let _ = std::fs::remove_dir_all(&dir);
}

/// What a page of the pad tests runs before the host: the scripted `navigator.getGamepads` (its pads are `window.__pads`), the motors' log and the errors.
const PAD_PRE: &str = "window.__errs = []; const oe = console.error; console.error = (...a) => { window.__errs.push(a.join(' ')); oe.apply(console, a); }; window.addEventListener('error', (e) => window.__errs.push(String(e.message)));\n\
    window.__rumble = []; window.__pads = [null, null, null, null];\n\
    navigator.getGamepads = () => window.__pads;\n\
    window.__mk = (over) => Object.assign({ index: 0, connected: true, mapping: 'standard', id: 'scripted pad', timestamp: 0, buttons: Array.from({ length: 17 }, () => ({ pressed: false, value: 0 })), axes: [0, 0, 0, 0], vibrationActuator: { playEffect: (type, p) => { window.__rumble.push(type + ':' + p.weakMagnitude + ':' + p.strongMagnitude); return Promise.resolve('complete'); }, reset: () => { window.__rumble.push('reset'); return Promise.resolve('complete'); } } }, over || {});";

/// Frames on a timer of 16 ms: the page's own time passes only while the server answers, and the browser's frames then come far apart; a test that
/// counts on a frame for each step of its script asks for these.
const TIMER_FRAMES: &str = "window.requestAnimationFrame = (cb) => setTimeout(() => cb(performance.now()), 16);";

/// The helpers of the scripts that drive the scripted pads.
const PAD_SCRIPT_HEAD: &str = "const until = async (f) => { for (let i = 0; i < 150; i++) { if (f()) return true; await fetch('tick?' + i); } return false; };\n\
    const mk = window.__mk;\n\
    const press = (g, i, v) => { g.buttons[i] = { pressed: v > 0.5, value: v }; };\n\
    const lines = () => $('log').textContent;\n\
    const dp = () => $('log').getAttribute('data-pad') || '';\n\
    const log = []; const push0 = log.push.bind(log); log.push = (x) => { push0(x); $('result').textContent = log.join(';') + ' ...'; };";

/// Sound in a page (5.9a, `tests/web/audio.sq`, `std.audio_web`): the page makes its `AudioContext` at the first key, runs an
/// AudioWorklet that asks the module for blocks, and the module's mixer answers: the context's clock advances, blocks are pulled
/// and they hold sound, and nothing is reported as an error. (The test's keys are not a person's gestures: the browser is let to
/// play without one, `--autoplay-policy`.)
#[test]
fn sound_runs_in_a_browser_and_blocks_are_pulled() {
    let Some(browser) = browser() else {
        eprintln!("skipped: no Chromium-family browser (SIQOD_BROWSER=path)");
        return;
    };
    let site = common::scratch("web-audio");
    let dir = common::program("audio.sq", &example("audio.sq"));
    let built = build_page(&dir, "audio.sq", &site, "audio", &[]);
    assert_eq!(built.status, 0, "{}", built.stderr);
    let pre = "window.__errs = []; const oe = console.error; console.error = (...a) => { window.__errs.push(a.join(' ')); oe.apply(console, a); }; window.addEventListener('error', (e) => window.__errs.push(String(e.message)));";
    let script = "const until = async (f) => { for (let i = 0; i < 600; i++) { if (f()) return true; await fetch('tick?' + i); } return false; };
        const key = (k) => window.dispatchEvent(new KeyboardEvent('keydown', { key: k, cancelable: true }));
        const log = [];
        log.push('ready=' + await until(() => $('log').textContent.includes('ready')));
        key('a');
        log.push('state=' + (await until(() => siq.audio.state === 'running') ? 'running' : siq.audio.state));
        log.push('mode=' + (await until(() => siq.audio.mode !== '') ? siq.audio.mode : 'none'));
        log.push('played=' + await until(() => { key('b'); return /play [0-9]+ b/.test($('log').textContent); }));
        log.push('pulls=' + await until(() => siq.audio.pulls > 3 && siq.audio.frames >= 3072));
        log.push('peak=' + await until(() => siq.audio.peak > 0.1));
        const t1 = siq.audio.time;
        log.push('time=' + await until(() => siq.audio.time > t1 + 0.05));
        log.push('errors=' + window.__errs.length + (window.__errs.length ? ' ' + window.__errs.join('|') : ''));
        log.push(siq.status);
        $('result').textContent = log.join(';');";
    // Once with the AudioWorklet, once on a page that has none (the ScriptProcessor does the same).
    let no_worklet = "Object.defineProperty(AudioContext.prototype, 'audioWorklet', { get() { return undefined; } });";
    for (mode, extra) in [("worklet", ""), ("script", no_worklet)] {
        std::fs::write(site.join("drive.html"), drive_with("audio", &format!("{pre}{extra}"), script)).unwrap();
        let port = serve(site.clone());
        let dom = visit_with(&browser, &format!("http://127.0.0.1:{port}/drive.html"), 60000, &["--autoplay-policy=no-user-gesture-required"]);
        let want = format!("ready=true;state=running;mode={mode};played=true;pulls=true;peak=true;time=true;errors=0;exited");
        assert_eq!(text_of(&dom, "pre", "result").as_deref(), Some(want.as_str()), "{dom}");
    }
    let _ = std::fs::remove_dir_all(&site);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The `until` helper of the scripts below: waits (in the page's own time, which passes while the server answers) for `f`, at most 600 answers.
const UNTIL: &str = "const until = async (f) => { for (let i = 0; i < 600; i++) { if (f()) return true; await fetch('tick?' + i); } return false; };\n";

/// Pointers, wheel, keys, composition and the clipboard events (5.5e, `tests/web/pointer.sq`): a pen, a touch, the three places of a pointer on a canvas that
/// is shown smaller than its pixels on a display of twice the density, a wheel in lines, modifiers, the text of an input method, a paste, a copy, and the
/// refusals of pointer lock and fullscreen that a page that was not clicked by a person gets (the answers are real: the events `pointerlockerror` and
/// `fullscreenerror` of the browser).
#[test]
fn pointers_wheel_keys_composition_and_clipboard_events_carry_their_fields() {
    let Some(browser) = browser() else {
        eprintln!("skipped: no Chromium-family browser (SIQOD_BROWSER=path)");
        return;
    };
    let site = common::scratch("web-pointer");
    let dir = common::program("pointer.sq", &example("pointer.sq"));
    let built = build_page(&dir, "pointer.sq", &site, "pointer", &[]);
    assert_eq!(built.status, 0, "{}", built.stderr);
    let script = format!(
        "{UNTIL}const cv = $('cv');
        await until(() => $('log').textContent.includes('ready'));
        const r = cv.getBoundingClientRect();
        const at = (x, y) => ({{ clientX: r.left + x, clientY: r.top + y }});
        cv.dispatchEvent(new PointerEvent('pointerdown', {{ ...at(100, 50), pointerType: 'pen', pointerId: 9, isPrimary: true, button: 0, buttons: 1, pressure: 0.5, bubbles: true }}));
        cv.dispatchEvent(new PointerEvent('pointermove', {{ ...at(101, 51), pointerType: 'touch', pointerId: 10, movementX: 3, movementY: -2, bubbles: true }}));
        cv.dispatchEvent(new WheelEvent('wheel', {{ deltaX: 0, deltaY: 3, deltaMode: 1, cancelable: true }}));
        window.dispatchEvent(new KeyboardEvent('keydown', {{ key: 'ArrowUp', code: 'ArrowUp', ctrlKey: true, altKey: true, metaKey: true }}));
        window.dispatchEvent(new KeyboardEvent('keydown', {{ key: 'Process', code: 'KeyA', isComposing: true, shiftKey: true }}));
        document.dispatchEvent(new CompositionEvent('compositionend', {{ data: 'kana', bubbles: true }}));
        const dt = new DataTransfer(); dt.setData('text/plain', 'pasted text');
        document.dispatchEvent(new ClipboardEvent('paste', {{ clipboardData: dt, bubbles: true }}));
        const cp = new DataTransfer();
        const ce = new ClipboardEvent('copy', {{ clipboardData: cp, bubbles: true, cancelable: true }});
        document.dispatchEvent(ce);
        cv.dispatchEvent(new MouseEvent('click', {{ bubbles: true }}));
        const refused = await until(() => $('log').textContent.includes('lock refused') && $('log').textContent.includes('fullscreen refused'));
        $('result').textContent = $('log').textContent + 'copied ' + cp.getData('text/plain') + ' prevented ' + ce.defaultPrevented + ' refused ' + refused + ' ratio ' + devicePixelRatio + ' ' + siq.status;"
    );
    std::fs::write(site.join("drive.html"), drive("pointer", &script)).unwrap();
    let port = serve(site.clone());
    // A display of twice the density: the CSS pixels of the canvas (200 by 100) are 400 by 200 device pixels, its own pixels are 600 by 300.
    let dom = visit_with(&browser, &format!("http://127.0.0.1:{port}/drive.html"), 30000, &["--force-device-scale-factor=2"]);
    let log = text_of(&dom, "pre", "result").unwrap_or_default();
    let want = [
        "down pen/2 id 9 primary true button 0 buttons 1 pressure 0.50",
        "at canvas 300.0,150.0 css 100.0,50.0 device 200.0,100.0",
        "move touch 3.0,-2.0 3.0,-2.0",
        "wheel 0.0,3.0 mode 1",
        "key ArrowUp ArrowUp repeat false ctrl true alt true meta true shift false composing false",
        "key Process KeyA repeat false ctrl false alt false meta false shift true composing true",
        "composed kana",
        "paste pasted text",
        "copy\n",
        "lock refused",
        "fullscreen refused",
        "copied from the page prevented true refused true ratio 2 exited",
    ];
    for line in want {
        assert!(log.contains(line), "missing {line:?} in\n{log}\n{dom}");
    }
    let _ = std::fs::remove_dir_all(&site);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A canvas that holds one pixel for each device pixel (5.5e, `tests/web/resize.sq`, `follow_client_size`): the page's `ResizeObserver` is the real one, the
/// display has twice the density (`--force-device-scale-factor`), the canvas is made larger by the page, and its pixels follow. The color scheme, the
/// change of the device pixel ratio and the clipboard are scripted (`matchMedia` and `navigator.clipboard` replaced before the host starts): a headless
/// browser follows the system's color scheme, never changes its density by itself, and leaves a clipboard question unanswered.
#[test]
fn a_canvas_follows_its_size_in_device_pixels_and_the_page_reports_its_scheme_and_clipboard() {
    let Some(browser) = browser() else {
        eprintln!("skipped: no Chromium-family browser (SIQOD_BROWSER=path)");
        return;
    };
    let site = common::scratch("web-resize");
    let dir = common::program("resize.sq", &example("resize.sq"));
    let built = build_page(&dir, "resize.sq", &site, "resize", &[]);
    assert_eq!(built.status, 0, "{}", built.stderr);
    let pre = "window.__mq = {}; const real = window.matchMedia.bind(window);
        window.matchMedia = (q) => { if (q.includes('prefers-color-scheme') || q.includes('resolution')) { return window.__mq[q] || (window.__mq[q] = { matches: false, media: q, ls: [], addEventListener(t, h) { this.ls.push(h); }, removeEventListener(t, h) { this.ls = this.ls.filter((x) => x !== h); } }); } return real(q); };
        window.__flip = (q, v) => { const m = window.__mq[q]; m.matches = v; for (const h of m.ls.slice()) h({ matches: v }); };
        let clip = ''; Object.defineProperty(navigator, 'clipboard', { value: { writeText: async (t) => { clip = t; }, readText: async () => clip }, configurable: true });";
    let script = format!(
        "{UNTIL}const cv = $('cv');
        const has = (s) => $('log').textContent.includes(s);
        const r1 = await until(() => has('resize css 200.0x100.0 device 400x200 ratio 2.0'));
        const size1 = cv.width + 'x' + cv.height;
        cv.style.width = '300px';
        const r2 = await until(() => has('resize css 300.0x100.0 device 600x200 ratio 2.0'));
        const size2 = cv.width + 'x' + cv.height;
        const b = cv.getBoundingClientRect();
        cv.dispatchEvent(new PointerEvent('pointerdown', {{ clientX: b.left + 50, clientY: b.top + 25, bubbles: true }}));
        window.__flip('(prefers-color-scheme: dark)', true);
        Object.defineProperty(window, 'devicePixelRatio', {{ value: 1.5, configurable: true }});
        window.__flip('(resolution: 2dppx)', false);
        cv.dispatchEvent(new MouseEvent('click', {{ bubbles: true }}));
        const clip = await until(() => has('read true hello'));
        document.dispatchEvent(new KeyboardEvent('keydown', {{ key: 'v', bubbles: true }}));
        const key = await until(() => has('key read true 5'));
        $('result').textContent = $('log').textContent + [r1, size1, r2, size2, clip, key, siq.status].join(' ');"
    );
    std::fs::write(site.join("drive.html"), drive_with("resize", pre, &script)).unwrap();
    let port = serve(site.clone());
    let dom = visit_with(&browser, &format!("http://127.0.0.1:{port}/drive.html"), 60000, &["--force-device-scale-factor=2"]);
    let log = text_of(&dom, "pre", "result").unwrap_or_default();
    let want = [
        "scheme now light reduced ",
        "resize css 200.0x100.0 device 400x200 ratio 2.0",
        "resize css 300.0x100.0 device 600x200 ratio 2.0",
        // The place in the canvas follows the pixels of the picture: 50 CSS pixels are 100 device pixels and, the canvas being 1:1, 100 of its own.
        "pointer device 100.0,50.0 canvas 100.0,50.0",
        "scheme dark",
        "scale 1.50 matches true",
        "wrote true",
        "read true hello",
        "key read true 5",
        "true 400x200 true 600x200 true true exited",
    ];
    for line in want {
        assert!(log.contains(line), "missing {line:?} in\n{log}\n{dom}");
    }
    let _ = std::fs::remove_dir_all(&site);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Tasks that wait for the page (5.5d1, `tests/web/frames.sq`, `std.web_task`): a task waits for five frames the test pumps, another for two `fetch` answers
/// and a timer of the page, a click is answered meanwhile, and the handler slots the waits used are given back.
#[test]
fn tasks_wait_for_frames_and_answers_of_the_page() {
    let Some(browser) = browser() else {
        eprintln!("skipped: no Chromium-family browser (SIQOD_BROWSER=path)");
        return;
    };
    let site = common::scratch("web-frames");
    let dir = common::program("frames.sq", &example("frames.sq"));
    let built = build_page(&dir, "frames.sq", &site, "frames", &[]);
    assert_eq!(built.status, 0, "{}", built.stderr);
    std::fs::write(site.join("hello.txt"), "hello page").unwrap();
    let queue = "const q = []; let now = 1000; window.requestAnimationFrame = (f) => { q.push(f); return q.length; }; window.cancelAnimationFrame = () => {}; window.pending = () => q.length; window.pumpFrame = (ms) => { now += ms; for (const f of q.splice(0)) f(now); };";
    let script = format!(
        "{UNTIL}const has = (s) => $('log') && $('log').textContent.includes(s);
        await until(() => $('inc'));
        for (let i = 0; i < 5; i++) {{
            const got = await until(() => window.pending() > 0);
            if (!got) break;
            window.pumpFrame(16);
            if (i === 1) $('inc').click();
        }}
        const done = await until(() => has('done '));
        $('result').textContent = $('log').textContent + done + ' ' + siq.status;"
    );
    std::fs::write(site.join("drive.html"), drive_raw("frames", queue, &script)).unwrap();
    let port = serve(site.clone());
    let dom = visit(&browser, &format!("http://127.0.0.1:{port}/drive.html"), 60000);
    let log = text_of(&dom, "pre", "result").unwrap_or_default();
    for line in ["frame 1 at 1.016", "frame 2 at 1.032", "frame 3 at 1.048", "frame 4 at 1.064", "frame 5 at 1.080", "click 1", "fetch 200 hello page", "missing 404", "waited", "done 7 clicks 1 slots 2 next "] {
        assert!(log.contains(line), "missing {line:?} in\n{log}\n{dom}");
    }
    // Five frames, two answers and a timer used slots one after another: the number the next handler gets is small, not nine.
    let next: i64 = log.split("next ").nth(1).and_then(|s| s.split_whitespace().next()).and_then(|s| s.parse().ok()).unwrap_or(99);
    assert!((0..=3).contains(&next), "the next handler is number {next}\n{log}");
    assert!(log.contains("true exited") || log.trim_end().ends_with("exited"), "{log}");
    let _ = std::fs::remove_dir_all(&site);
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- The server of the net page (5.5f): the files of a directory and, besides them, the paths the page's requests go to.

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6u32),
            };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        h = [h[0].wrapping_add(a), h[1].wrapping_add(b), h[2].wrapping_add(c), h[3].wrapping_add(d), h[4].wrapping_add(e)];
    }
    let mut out = [0u8; 20];
    for (i, v) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

fn base64(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

/// A frame of a WebSocket from the server (never masked).
fn ws_frame(op: u8, payload: &[u8]) -> Vec<u8> {
    let mut f = vec![0x80 | op, payload.len() as u8];
    f.extend_from_slice(payload);
    f
}

fn serve_net(dir: PathBuf) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let finished = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let dir = dir.clone();
            let finished = finished.clone();
            std::thread::spawn(move || net_request(stream, &dir, &finished));
        }
    });
    port
}

fn net_reply(stream: &mut TcpStream, status: &str, extra: &str, body: &[u8]) {
    let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n", body.len());
    let _ = stream.write_all(body);
}

fn net_request(mut stream: TcpStream, dir: &Path, finished: &std::sync::atomic::AtomicBool) {
    let mut head = vec![];
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") && head.len() < 16384 {
        match stream.read(&mut byte) {
            Ok(1) => head.push(byte[0]),
            _ => return,
        }
    }
    let text = String::from_utf8_lossy(&head).to_string();
    let mut lines = text.lines();
    let first = lines.next().unwrap_or("");
    let method = first.split(' ').next().unwrap_or("").to_string();
    let target = first.split(' ').nth(1).unwrap_or("/");
    let path = target.split(['?', '#']).next().unwrap_or("/").trim_start_matches('/').to_string();
    let headers: Vec<(String, String)> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_string())).collect();
    let header = |name: &str| headers.iter().find(|h| h.0 == name).map(|h| h.1.clone()).unwrap_or_default();
    let mut body = vec![0u8; header("content-length").parse().unwrap_or(0)];
    if !body.is_empty() && stream.read_exact(&mut body).is_err() {
        return;
    }
    match path.as_str() {
        // What the request carried, back: method, CSRF header, content type and body; the answer has a header of its own.
        "echo" => {
            let said = format!("{method}|{}|{}|{}", header("x-csrf-token"), header("content-type"), String::from_utf8_lossy(&body));
            net_reply(&mut stream, "200 OK", "X-Seen: yes\r\n", said.as_bytes());
        }
        "slow" => {
            std::thread::sleep(std::time::Duration::from_millis(2500));
            net_reply(&mut stream, "200 OK", "", b"late");
        }
        "slowup" => {
            std::thread::sleep(std::time::Duration::from_millis(3000));
            net_reply(&mut stream, "200 OK", "", b"late");
        }
        // The names of the fields of a multipart body, in order, and the name of the file.
        "up" => {
            let all = String::from_utf8_lossy(&body).to_string();
            let mut names = vec![];
            let mut file = String::new();
            for part in all.split("form-data; name=\"").skip(1) {
                names.push(part.split('"').next().unwrap_or("").to_string());
                if let Some(f) = part.split("filename=\"").nth(1) {
                    file = f.split('"').next().unwrap_or("").to_string();
                }
            }
            net_reply(&mut stream, "200 OK", "", format!("fields:{};file:{file}", names.join(",")).as_bytes());
        }
        // The page's own script ends by asking for `finish`: until then `hold.js` is a script that does not arrive, and a document is not dumped before it has loaded. The browser
        // runs in real time, as a timeout and a socket need (`--virtual-time-budget` stops the page's timers while a request is open).
        "hold.js" => {
            for _ in 0..12000 {
                if finished.load(std::sync::atomic::Ordering::SeqCst) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            net_reply(&mut stream, "200 OK", "", b"");
        }
        "finish" => {
            finished.store(true, std::sync::atomic::Ordering::SeqCst);
            net_reply(&mut stream, "200 OK", "", b"done");
        }
        // An echo: a text comes back with `echo:` before it, bytes come back reversed, a close frame is answered with the same code.
        "ws" => {
            let accept = base64(&sha1(format!("{}258EAFA5-E914-47DA-95CA-C5AB0DC85B11", header("sec-websocket-key")).as_bytes()));
            let _ = write!(stream, "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n");
            loop {
                let mut h = [0u8; 2];
                if stream.read_exact(&mut h).is_err() {
                    return;
                }
                let op = h[0] & 15;
                let mut n = (h[1] & 127) as usize;
                if n == 126 {
                    let mut x = [0u8; 2];
                    let _ = stream.read_exact(&mut x);
                    n = u16::from_be_bytes(x) as usize;
                }
                let mut mask = [0u8; 4];
                if h[1] & 128 != 0 {
                    let _ = stream.read_exact(&mut mask);
                }
                let mut p = vec![0u8; n];
                if stream.read_exact(&mut p).is_err() {
                    return;
                }
                for (i, b) in p.iter_mut().enumerate() {
                    *b ^= mask[i % 4];
                }
                let sent = match op {
                    1 => stream.write_all(&ws_frame(1, format!("echo:{}", String::from_utf8_lossy(&p)).as_bytes())),
                    2 => {
                        p.reverse();
                        stream.write_all(&ws_frame(2, &p))
                    }
                    8 => {
                        let _ = stream.write_all(&ws_frame(8, &[3, 232]));
                        return;
                    }
                    9 => stream.write_all(&ws_frame(10, &p)),
                    _ => Ok(()),
                };
                if sent.is_err() {
                    return;
                }
            }
        }
        // A stream with two events, then silence (a comment now and then) until the page closes it.
        "events" => {
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: keep-alive\r\n\r\ndata: one\n\nevent: like\nid: 7\ndata: two\n\n");
            while stream.write_all(b": keep\n\n").is_ok() {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
        _ => {
            let file = dir.join(&path);
            let data = if path.contains("..") { None } else { std::fs::read(&file).ok() };
            let kind = match file.extension().and_then(|e| e.to_str()) {
                Some("html") => "text/html; charset=utf-8",
                Some("js") => "text/javascript",
                Some("wasm") => "application/wasm",
                _ => "application/octet-stream",
            };
            match data {
                Some(b) => {
                    let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", b.len());
                    let _ = stream.write_all(&b);
                }
                None => net_reply(&mut stream, "404 Not Found", "", b"no"),
            }
        }
    }
}

/// A page of requests, a list, a watch, sockets, a form and uploads (5.5f, `tests/web/net.sq`; CF-06 to CF-09) in a real browser against a real server: the request carries its CSRF header and
/// JSON type and the answer's header is read, a timeout and an abort end their requests with their reasons, one handler serves the clicks on a list, the watch on the sentinel sees
/// the page scrolled, the WebSocket echoes and closes with 1000, the event stream brings two events and is closed, a chosen file is read, and the multipart upload reports its
/// progress and its answer and can be aborted. The lines are the ones the page for tests (`tests/web_fake.rs`) gives.
#[test]
fn the_net_page_works_in_a_browser() {
    let Some(browser) = browser() else {
        eprintln!("skipped: no Chromium-family browser (SIQOD_BROWSER=path)");
        return;
    };
    let site = common::scratch("web-net");
    let dir = common::program("net.sq", &example("net.sq"));
    let built = build_page(&dir, "net.sq", &site, "net", &[]);
    assert_eq!(built.status, 0, "{}", built.stderr);
    let script = "const until = async (f) => { for (let i = 0; i < 1500; i++) { if (f()) return true; await sleep(20); } return false; };
        const text = (id) => $(id).textContent;
        const out = [];
        const rec = (id) => { out.push(id + '=' + text(id)); $('result').textContent = out.join('\\n'); };
        const frames = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
        const bottom = async () => { window.scrollTo(0, document.body.scrollHeight); await frames(); };
        const top = async () => { window.scrollTo(0, 0); await frames(); };
        await until(() => $('b-echo'));
        out.push('dom=' + text('dom'));
        $('b-echo').click(); await until(() => text('echo') !== ''); rec('echo');
        $('b-missing').click(); await until(() => text('missing') !== ''); rec('missing');
        $('b-timeout').click(); await until(() => text('timeout') !== ''); rec('timeout');
        $('b-slow').click(); await sleep(100); $('b-abort').click(); await until(() => text('slow') !== ''); rec('slow');
        document.querySelector('#item2 .like').click(); rec('delegate');
        document.querySelector('#item3 em').click(); rec('delegate');
        $('timeline').click(); rec('delegate');
        await until(() => text('seen') !== ''); rec('seen');
        await bottom(); await until(() => text('seen') === 'loads 1 true'); rec('seen');
        await top(); await until(() => text('seen') === 'loads 1 false'); rec('seen');
        await bottom(); await until(() => text('seen') === 'loads 2 true'); rec('seen');
        $('b-stop').click(); await top(); await sleep(400); rec('seen');
        $('b-ws').click(); await until(() => text('ws').includes('echo:hello'));
        $('b-ws-bin').click(); await until(() => text('ws').includes('bin 3 3')); rec('ws');
        $('b-ws-close').click(); await until(() => text('wsclose') !== ''); rec('wsclose');
        $('b-sse').click(); await until(() => text('sse').includes('like:two:7')); $('b-sse-close').click(); rec('sse');
        const dt = new DataTransfer(); dt.items.add(new File(['hello'], 'a.txt', { type: 'text/plain' })); $('file').files = dt.files;
        $('b-read').click(); await until(() => text('fileread') !== ''); rec('fileread');
        $('b-upload').click(); await until(() => text('upload') !== ''); rec('upload');
        $('b-upslow').click(); await sleep(100); $('b-upabort').click(); await until(() => text('upabort') !== ''); rec('upabort');
        $('result').textContent = out.join('\\n') + '\\nstatus=' + siq.status;
        await fetch('finish');";
    // The visit ends when the page has finished: `hold.js` is a script that arrives when the page asks for `finish`.
    let page = drive_raw("net", "", script).replace("<script src=\"net.js\"", "<script async src=\"hold.js\"></script>
<script src=\"net.js\"");
    std::fs::write(site.join("drive.html"), page).unwrap();
    let port = serve_net(site.clone());
    let dom = visit(&browser, &format!("http://127.0.0.1:{port}/drive.html"), 0);
    let result = text_of(&dom, "pre", "result").unwrap_or_default();
    for line in common::NET_PAGE_LINES {
        assert!(result.lines().any(|l| l == *line), "missing {line:?} in\n{result}\n{dom}");
    }
    assert!(result.lines().any(|l| l == "status=exited"), "{result}");
    let _ = std::fs::remove_dir_all(&site);
    let _ = std::fs::remove_dir_all(&dir);
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let target = to.join(p.file_name().unwrap());
        if p.is_dir() {
            copy(&p, &target);
        } else {
            std::fs::copy(&p, &target).unwrap();
        }
    }
}

fn node_present() -> bool {
    Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success())
}

/// The page of `tests/web/app5.sq` driven through the debugging protocol (5.5e6, `tests/cdp.mjs`): the page says when it is done, so no slow answer lets its time pass; a real click
/// and real keys reach the module's handlers; the accessibility tree and a screenshot are read; element handles given back, `@export(host)` functions the page calls and that
/// call the page, `MutationObserver` records, a streamed body and `std.http` over `fetch` (GET, POST with headers, 404, a refused connection, a request without CORS permission, a time
/// limit, bytes) run against a real server written in node. Needs a Chromium-family browser and node.
#[test]
fn the_app_page_runs_through_the_debugging_protocol() {
    let Some(browser) = browser() else {
        eprintln!("skipped: no Chromium-family browser (SIQOD_BROWSER=path)");
        return;
    };
    if !node_present() {
        eprintln!("skipped: no node on the path");
        return;
    }
    let site = common::scratch("web-app5");
    let dir = common::program("app5.sq", &example("app5.sq"));
    let built = build_page(&dir, "app5.sq", &site, "app5", &[]);
    assert_eq!(built.status, 0, "{}", built.stderr);
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cdp_app5.mjs");
    let mut cmd = Command::new("node");
    cmd.arg("--no-warnings").arg(script).arg(&browser).arg(&site);
    let out = common::run_limited(cmd, 240);
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
    for line in [
        // 100,000 elements made and given back: no handle is left (`web.handle_count()` and the host's own count).
        "handles=live 0",
        "live_handles_small=true",
        // The pieces arrive one by one (100 ms apart on the server) and the answer ends with its status.
        "stream=a|b|c spread true ended 200",
        "http=get 200 [\"tea\"] application/json",
        "http=post 201 {\"added\":\"milk\",\"count\":2} t1",
        "http=missing 404",
        "http=closed Net(Unreachable)",
        // A request to another origin that gives no permission fails as any network error does: the browser tells the page no more.
        "http=cors Net(Unreachable)",
        "http=hang Net(Timeout)",
        "http=png 11 137 71",
        // The page calls an export, and the module calls the page's own function.
        "export=42 double 21 notes [21]",
        "exports_listed=true",
        "clicks=2",
        "typed=typed hi!",
        "mutations=attributes data-a=1 +0 -0;childList = +1 -0;childList = +0 -1;childList = +1 -0",
        "ax_button=true",
        "ax_textbox=true",
        "screenshot_bytes_over_2000=true",
        "status=exited",
        "console_errors=[]",
    ] {
        assert!(out.stdout.lines().any(|l| l == line), "missing {line:?} in\n{}", out.stdout);
    }
    let _ = std::fs::remove_dir_all(&site);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The names a module imports from `env`, read from its import section (the page's functions it can call).
fn env_imports(wasm: &[u8]) -> Vec<String> {
    let names = [
        "web_x", "web_xb", "web_fetch", "web_storage_get", "web_storage_set", "web_clipboard", "web_push_state", "web_query", "web_set_text", "web_create", "web_canvas_new", "web_timeout",
        "audio_attach",
    ];
    names.iter().filter(|n| wasm.windows(n.len() + 1).any(|w| w[0] as usize == n.len() && &w[1..] == n.as_bytes())).map(|n| n.to_string()).collect()
}

/// A module has the authority of the effects its source declares and no more (5.5, item 4): the host's functions it imports are the ones its code calls, so a page that only
/// reads and writes the DOM cannot reach `fetch`, storage, history or the clipboard (they are not in its import table), and the numbered host function that carries requests,
/// sockets and observers (`web_x`) is imported only by a program that calls one of them. A call of a page function needs `!web`.
#[test]
fn a_module_imports_only_the_page_functions_its_code_calls() {
    let site = common::scratch("web-authority");
    let dom = "use std.web\nfn main() {\n    let b = web.query(\"#app\").unwrap()\n    b.set_text(\"hi\")\n}\n";
    let dir = common::program("dom_only.sq", dom);
    let built = build_page(&dir, "dom_only.sq", &site, "dom_only", &[]);
    assert_eq!(built.status, 0, "{}", built.stderr);
    let got = env_imports(&std::fs::read(site.join("dom_only.wasm")).unwrap());
    assert_eq!(got, ["web_query", "web_set_text"], "a page that only reads and writes the DOM imports only those");
    // A request adds the number-addressed functions `web_x` and `web_xb` and nothing of storage, history or the clipboard.
    let net = "use std.web\nfn main() {\n    let _a = web.fetch_with(web.request(\"GET\", \"/x\"), |_r| {})\n}\n";
    let dir2 = common::program("fetch_only.sq", net);
    let built = build_page(&dir2, "fetch_only.sq", &site, "fetch_only", &[]);
    assert_eq!(built.status, 0, "{}", built.stderr);
    let got = env_imports(&std::fs::read(site.join("fetch_only.wasm")).unwrap());
    assert_eq!(got, ["web_x", "web_xb"], "a request is the two numbered functions (`web_xb` reads the bytes of an answer) and nothing of storage, history or the clipboard");
    // A ceiling is held to: `siq run --ceiling` refuses the program before anything runs, a page that reaches `fetch` through `std.web_http` performs `!web` (not `!net`: the
    // sockets of `std.http` stay refused on a page), and a ceiling of `net` alone does not let it through.
    let http_src = "use std.web\nuse std.web_http\nfn main() {\n    let _r = web_http.get(\"/x\")\n}\n";
    let dir3 = common::program("http_page.sq", http_src);
    for (file, dirx) in [("dom_only.sq", &dir), ("http_page.sq", &dir3)] {
        for ceiling in ["stdio", "net", "fs"] {
            let o = common::siq_in(dirx, &["run", file, "--ceiling", ceiling]);
            assert_eq!(o.status, 2, "{file} under {ceiling}: {}{}", o.stdout, o.stderr);
            assert!(format!("{}{}", o.stdout, o.stderr).contains("refused (effects)") && format!("{}{}", o.stdout, o.stderr).contains("`!web`"), "{file} under {ceiling}: {}{}", o.stdout, o.stderr);
        }
        // `async` is an effect of the ceiling (9.724) and `web_http.get` waits for its answer through a task, so a page that makes the request is let through by `web,async`.
        let o = common::siq_in(dirx, &["run", file, "--ceiling", "web,async"]);
        assert!(!format!("{}{}", o.stdout, o.stderr).contains("refused (effects)"), "{file} under web,async: {}{}", o.stdout, o.stderr);
    }
    for d in [&site, &dir, &dir2, &dir3] {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// `examples/todo_web`: a to-do page and the server it talks to, one package. The page is built for the browser and the server for this machine (both with the compiler under
/// test), the server is started on a free port, and a real browser adds, toggles and removes items with real keys and clicks, reloads and finds the list (it lives on the
/// server), and reads the controls by name from the accessibility tree. Needs a Chromium-family browser and node.
#[test]
fn the_todo_example_works_in_a_browser_with_its_own_server() {
    let Some(browser) = browser() else {
        eprintln!("skipped: no Chromium-family browser (SIQOD_BROWSER=path)");
        return;
    };
    if !node_present() {
        eprintln!("skipped: no node on the path");
        return;
    }
    let pkg = common::scratch("web-todo-pkg");
    copy(&common::root().join("examples/todo_web"), &pkg);
    let dist = common::scratch("web-todo-dist");
    let page = build_page(&pkg, "src/main.sq", &dist, "todo", &[]);
    assert_eq!(page.status, 0, "{}", page.stderr);
    let exe = dist.join(if cfg!(windows) { "server.exe" } else { "server" });
    let server = common::siq_in(&pkg, &["build", "src/server.sq", "-o", exe.to_str().unwrap()]);
    assert_eq!(server.status, 0, "{}{}", server.stdout, server.stderr);
    let tested = common::siq_in(&pkg, &["test", "src/model.sq"]);
    assert_eq!(tested.status, 0, "{}{}", tested.stdout, tested.stderr);
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cdp_todo.mjs");
    let mut cmd = Command::new("node");
    cmd.arg("--no-warnings").arg(script).arg(&browser).arg(&exe).arg(&dist);
    let out = common::run_limited(cmd, 240);
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
    for line in [
        "start=0 items",
        "added=open:milk,open:tea,open:eggs",
        "status=3 items",
        "input_cleared=true",
        "toggled=open:milk,done:tea,open:eggs",
        "removed=done:tea,open:eggs",
        "add_button=done:tea,open:eggs,open:bread",
        "reloaded=done:tea,open:eggs,open:bread",
        "ax_textbox=true",
        "ax_add=true",
        "ax_remove=true",
        "ax_status=true",
        "screenshot_bytes_over_2000=true",
        "handles_small=true",
        "console_errors=[]",
    ] {
        assert!(out.stdout.lines().any(|l| l == line), "missing {line:?} in\n{}", out.stdout);
    }
    let _ = std::fs::remove_dir_all(&pkg);
    let _ = std::fs::remove_dir_all(&dist);
}
