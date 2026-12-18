//! The page for tests (5.5e4): `with web = web.fake() { ... }` (`compiler/std/web_fake.sq`) makes `std.web`, `std.web_task`, `std.input_web` and `std.audio_web` work on a
//! page in memory, on the interpreter, with no browser, so these tests really run on every host (`tests/web.rs` skips without a Chromium-family browser). What they hold
//! the fake to:
//!   - the functions one at a time (`tests/web_fake/basics.sq`: the tree and its selectors, timers on a clock the test moves, frames, events going up to the window, `fetch`
//!     answers, storage and history, canvases, clipboard, media queries, fullscreen, tasks);
//!   - the page programs of the browser tests (`tests/web/*.sq`) driven with the same events, with the lines the browser tests expect: the counter, `services`, pointers,
//!     the resizing canvas, input, frames and tasks, pads and sound;
//!   - the golden scenes of `gfx` on canvases: the CRC-32 of the pixels the page holds is the golden picture's, as in the browser;
//!   - the snake example (`examples/snake`) driven by scripted keys and a pad, a short sequence (each frame of the CPU renderer takes about two seconds on the interpreter);
//!   - all of it again NATIVELY (5.5e4a): every driver above is also built with `siq build` into an executable and must print what the interpreter printed (the page's own functions fail when
//!     reached natively, as on the interpreter, and the fake's word has a place of its own in the data area), and the browser tests' whole sequences of the games (the snake, the breakout and
//!     the platformer with keys, a touch pointer and a pad: `tests/web_fake/*_full.sq`) run on the fake natively, where a frame of the CPU renderer takes milliseconds.

mod common;

use std::path::Path;

fn read(rel: &str) -> String {
    std::fs::read_to_string(common::root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}")).replace("\r\n", "\n")
}

fn copy(from: &Path, to: &Path, skip: &[&str]) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_str().unwrap().to_string();
        if skip.contains(&name.as_str()) {
            continue;
        }
        let target = to.join(&name);
        if p.is_dir() {
            copy(&p, &target, skip);
        } else {
            std::fs::copy(&p, &target).unwrap();
        }
    }
}

/// The page program of `tests/web/FILE` made the `main` of a module (`pub`, its effects listed): `effects` is what `fn main() {` has to declare.
fn page_program(file: &str, effects: &str) -> String {
    let src = read(&format!("compiler/tests/web/{file}"));
    let mut out = String::new();
    for line in src.lines() {
        if line == "fn main() {" {
            out.push_str(&format!("pub fn main() {effects} {{\n"));
        } else if let Some(rest) = line.strip_prefix("fn main()") {
            out.push_str(&format!("pub fn main(){rest}\n"));
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

const MANIFEST: &str = "[package]\nname = \"fake_page\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"io\", \"env\", \"web\", \"audio\"]\n";

/// Runs the driver `tests/web_fake/DRIVER.sq` over the page program `src/page.sq` in a package of its own; the standard output.
fn drive(driver: &str, page: Option<(&str, &str)>) -> String {
    let dir = common::scratch(&format!("web-fake-{driver}"));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), MANIFEST).unwrap();
    if let Some((file, effects)) = page {
        std::fs::write(dir.join("src/page.sq"), page_program(file, effects)).unwrap();
    }
    std::fs::write(dir.join("src/main.sq"), read(&format!("compiler/tests/web_fake/{driver}.sq"))).unwrap();
    let out = common::siq_in(&dir, &["run", "src/main.sq"]);
    assert_eq!(out.status, 0, "{driver}: {}{}", out.stdout, out.stderr);
    assert!(!out.stderr.contains("warning"), "{driver}: {}", out.stderr);
    // The executable prints what the interpreter printed.
    let built = native(&dir, &[]);
    let got = out.stdout.replace("\r\n", "\n");
    assert_eq!(built, got, "{driver}: native differs from the interpreter");
    let _ = std::fs::remove_dir_all(&dir);
    got
}

/// The package in `dir` (its `src/main.sq` is the driver) built into an executable of this host and run with `args`: its standard output. The same program the interpreter runs,
/// as a native one: the page's functions fail when reached, and the fake's state has a word of the data area of its own.
fn native(dir: &Path, args: &[&str]) -> String {
    let exe = dir.join(if cfg!(windows) { "fake_page.exe" } else { "fake_page" });
    let built = common::siq_in(dir, &["build", "src/main.sq", "-o", exe.to_str().unwrap()]);
    assert_eq!(built.status, 0, "native build: {}{}", built.stdout, built.stderr);
    let o = common::run_exe(&exe, args);
    let (out, err) = (common::text(&o.stdout), common::text(&o.stderr));
    assert!(o.status.success(), "native run: {out}{err}");
    out
}

/// A package of the example `example` whose `src/main.sq` is the driver `tests/web_fake/DRIVER.sq` and whose page program is `src/page.sq` (the example's own `src/main.sq`).
fn game_package(example: &str, driver: &str) -> std::path::PathBuf {
    let pkg = common::scratch(&format!("web-fake-{driver}"));
    copy(&common::root().join("examples").join(example), &pkg, &[]);
    std::fs::copy(pkg.join("src/main.sq"), pkg.join("src/page.sq")).unwrap();
    std::fs::write(pkg.join("src/main.sq"), read(&format!("compiler/tests/web_fake/{driver}.sq"))).unwrap();
    let manifest = std::fs::read_to_string(pkg.join("siq.toml")).unwrap();
    if !manifest.contains("\"io\"") {
        std::fs::write(pkg.join("siq.toml"), manifest.replace("allow = [", "allow = [\"io\", ")).unwrap();
    }
    pkg
}

fn assert_lines(got: &str, want: &[&str]) {
    for line in want {
        assert!(got.lines().any(|l| l == *line) || got.contains(&format!("{line}\n")), "missing {line:?} in\n{got}");
    }
}

#[test]
fn each_function_of_the_page_works_on_the_page_for_tests() {
    let dir = common::scratch("web-fake-basics");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("basics.sq"), read("compiler/tests/web_fake/basics.sq")).unwrap();
    let out = common::siq_in(&dir, &["test", "basics.sq"]);
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
    assert!(out.stdout.contains("9 passed, 0 failed"), "{}", out.stdout);
    // The same nine tests as functions of an executable (a `test` block becomes a function, `main` runs them in order and says each is done).
    let src = read("compiler/tests/web_fake/basics.sq");
    let mut prog = String::new();
    let mut n = 0;
    for line in src.lines() {
        if line.starts_with("test \"") && line.ends_with(" {") {
            n += 1;
            prog.push_str(&format!("fn t{n}() !web !audio !async {{\n"));
        } else {
            prog.push_str(line);
            prog.push('\n');
        }
    }
    prog.push_str("fn main() !io !web !audio !async {\n");
    for k in 1..=n {
        prog.push_str(&format!("    t{k}()\n    print(\"t{k} done\")\n"));
    }
    prog.push_str("}\n");
    assert_eq!(n, 9);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), MANIFEST).unwrap();
    std::fs::write(dir.join("src/main.sq"), prog).unwrap();
    let want: String = (1..=9).map(|k| format!("t{k} done\n")).collect();
    assert_eq!(native(&dir, &[]), want);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_counter_and_services_pages_give_the_values_of_their_browser_tests() {
    // The browser test: `0;3;true;exited`.
    let got = drive("counter", Some(("counter.sq", "!web")));
    assert_lines(&got, &["0;3;true", "console [\"log: counter ready\"]"]);
    // The browser test's lines, one per element (the address is the fake's own).
    let got = drive("services", Some(("services.sq", "!web")));
    assert_lines(
        &got,
        &[
            "stored=kept",
            "missing=false",
            "removed=false",
            "where=http://localhost/index.html?moved=1",
            "later=timer fired",
            "fetched=200 from the server",
            "not_found=404",
            "value=typed",
            "key=a 1 keydown",
            "title=services",
            "prevented=true",
            "requests [\"GET data.txt\", \"GET missing.txt\"]",
        ],
    );
}

#[test]
fn requests_with_headers_delegation_watches_sockets_streams_and_uploads_on_the_page_for_tests() {
    // `tests/web/net.sq` (CF-06 to CF-09) with the lines `the_net_page_works_in_a_browser` expects of the browser, and what only the fake can see: the requests as the program made
    // them, the messages it sent, the watches and streams it left open.
    let got = drive("net", Some(("net.sq", "!web")));
    assert_lines(&got, common::NET_PAGE_LINES);
    assert_lines(
        &got,
        &[
            "ws=open sent [\"hello\"] open true",
            "sent bytes [1, 2, 3]",
            "socket open false sockets 1 ws://localhost/ws",
            "watches 0",
            "source closed true http://localhost/events",
            "sent POST echo creds include timeout 0 upload false aborted false auth - kind - form 0",
            "sent GET missing creds  timeout 0 upload false aborted false auth Bearer u kind - form 0",
            "sent GET slow creds  timeout 200 upload false aborted false auth - kind - form 0",
            "sent GET slow creds  timeout 0 upload false aborted true auth - kind - form 0",
            "sent POST up creds  timeout 0 upload true aborted false auth - kind - form 4",
            "sent PUT slowup creds  timeout 0 upload true aborted true auth - kind avatar form 3",
        ],
    );
}

#[test]
fn each_function_of_requests_the_dom_watches_sockets_streams_forms_and_uploads_works_on_the_page_for_tests() {
    // `tests/web_fake/net_api.sq`: every function of 5.5f one line a check, the interpreter and the executable alike (`drive` compares them); the handler slots are back at where they were.
    let got = drive("net_api", None);
    assert_eq!(got, read("compiler/tests/web_fake/net_api.expected"), "net_api output");
}

#[test]
fn handles_streams_mutations_bytes_and_http_calls_work_on_the_page_for_tests() {
    // `tests/web_fake/page5.sq` (5.5f5, 5.5e5): element handles given back (the count falls, 2,000 made and released leave none), a body streamed in pieces and cut, a time limit and a
    // failure, `MutationObserver` records that come after the code that made them, `std.web_http` over the page's `fetch`, and the waits of `std.web_task` for them; the interpreter and the
    // executable alike. The handler slots are back at where they were.
    let got = drive("page5", None);
    assert_eq!(got, read("compiler/tests/web_fake/page5.expected"), "page5 output");
}

#[test]
fn pointers_wheel_keys_composition_and_clipboard_carry_their_fields_on_the_page_for_tests() {
    let got = drive("pointer", Some(("pointer.sq", "!web")));
    // The lines `pointers_wheel_keys_composition_and_clipboard_events_carry_their_fields` expects of the browser.
    assert_lines(
        &got,
        &[
            "down pen/2 id 9 primary true button 0 buttons 1 pressure 0.50",
            "at canvas 300.0,150.0 css 100.0,50.0 device 200.0,100.0",
            "move touch 3.0,-2.0 3.0,-2.0",
            "wheel 0.0,3.0 mode 1",
            "key ArrowUp ArrowUp repeat false ctrl true alt true meta true shift false composing false",
            "key Process KeyA repeat false ctrl false alt false meta false shift true composing true",
            "composed kana",
            "paste pasted text",
            "copy",
            "lock refused",
            "fullscreen refused",
            "copied from the page clipboard from the page",
            // A script's click is no gesture; a person's click is answered.
            "fullscreen false locked false",
            "fullscreen true locked true",
        ],
    );
}

#[test]
fn a_canvas_follows_its_size_and_the_page_reports_its_scheme_and_clipboard_on_the_page_for_tests() {
    let got = drive("resize", Some(("resize.sq", "!web")));
    assert_lines(
        &got,
        &[
            "scheme now light reduced false",
            "resize css 200.0x100.0 device 400x200 ratio 2.0",
            "resize css 300.0x100.0 device 600x200 ratio 2.0",
            "pointer device 100.0,50.0 canvas 100.0,50.0",
            "scheme dark",
            "scale 1.50 matches true",
            // The observer reports the new pixels too, which the real display's zoom would also do.
            "resize css 300.0x100.0 device 450x150 ratio 1.5",
            "wrote true",
            "read true hello",
            "key read true 5",
            "(400, 200) (600, 200) hello",
        ],
    );
}

#[test]
fn keys_places_touches_wheel_and_frames_on_the_page_for_tests() {
    let got = drive("input", Some(("input.sq", "!web")));
    assert_lines(
        &got,
        &[
            "ratio ok true window ok true fullscreen false locked false",
            "key a KeyA repeat false shift false",
            "document keyup a",
            "key A KeyA repeat true shift true",
            // The canvas is 200 by 100 pixels shown at 400 by 200: the place is in its own pixels.
            "down 50.0 25.0 button 0 pointer 1 kind pointerdown",
            "wheel 0.0 3.0",
            "touches 2 1:10.0,5.0 2:50.0,25.0 changed 1 first 50.0",
            "frame 1 dt 0.000 time 17",
            "frame 2 dt 0.017 time 33",
            "frame 4 dt 0.017 time 67",
            "wheel default prevented true pending 0",
        ],
    );
    assert!(!got.contains("frame 5"), "the loop stops itself at the fourth frame:\n{got}");
}

#[test]
fn tasks_wait_for_frames_and_answers_of_the_page_for_tests() {
    // `tests/web/frames.sq` as `tasks_wait_for_frames_and_answers_of_the_page` has it in the browser: five frames, two answers and a timer of the page, a click meanwhile, the slots given back.
    let got = drive("frames", Some(("frames.sq", "!web !async")));
    assert_lines(
        &got,
        &["frame 1 at 0.017", "frame 2 at 0.033", "frame 3 at 0.050", "frame 4 at 0.067", "frame 5 at 0.083", "click 1", "fetch 200 hello page", "missing 404", "waited", "done 7 clicks 1 slots 2 next 2", "now 83 pending 0"],
    );
}

#[test]
fn pads_and_sound_on_the_page_for_tests() {
    let got = drive("pad", Some(("pad.sq", "!web")));
    assert_lines(
        &got,
        &[
            "none connected 0 a false right false guide false back false lx 0 ly 0 rx 0 lt 0 rt 0",
            "connected 1 a true right true guide true back true lx 100 ly 0 rx -100 lt 100 rt 0",
            "event pad 0 kind 1 button -1",
            "event pad 0 kind 3 button 0",
            "event pad 0 kind 3 button 14",
            "event pad 0 kind 4 button 0",
            "event pad 0 kind 2 button -1",
            // X asks for a rumble and B for the end of it, as in the browser test (`dual-rumble:0.5:0.25,reset`).
            "rumbles [(0, 0.5, 0.25), (0, 0.0, 0.0)]",
        ],
    );
    let got = drive("audio", Some(("audio.sq", "!web !audio")));
    assert_lines(
        &got,
        &["ready false", "after a script's key false", "ready true", "pulled 1024 peak above 0 true", "silent x", "play 1 b voices 1", "play 2 t voices 2"],
    );
}

/// The golden scenes of `gfx` on canvases (`gfx_scenes_on_canvases_are_the_golden_pictures`): the CRC of the pixels the page holds is the golden picture's.
#[test]
fn gfx_scenes_on_canvases_are_the_golden_pictures_on_the_page_for_tests() {
    let pkg = common::scratch("web-fake-scenes");
    copy(&common::root().join("compiler/tests/gfx"), &pkg, &["golden"]);
    let manifest = std::fs::read_to_string(pkg.join("siq.toml")).unwrap().replace("allow = [\"io\", \"fs\", \"env\"]", "allow = [\"io\", \"fs\", \"env\", \"web\", \"audio\"]");
    std::fs::write(pkg.join("siq.toml"), manifest).unwrap();
    std::fs::remove_file(pkg.join("src/main.sq")).unwrap();
    std::fs::write(pkg.join("src/page.sq"), read("compiler/tests/web/canvas.sq")).unwrap();
    std::fs::write(pkg.join("src/main.sq"), read("compiler/tests/web_fake/scenes.sq")).unwrap();
    let expected = read("compiler/tests/gfx/expected.txt");
    let picked = ["rect_aligned", "circle", "gear", "grad_radial", "clip_star", "fmt_rgb565_dither", "triangle", "rect_fractional"];
    let mut args = vec!["run", "src/main.sq", "--"];
    args.extend(picked);
    let out = common::siq_in(&pkg, &args);
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
    let want: Vec<&str> = picked.iter().map(|n| expected.lines().find(|l| l.starts_with(&format!("{n} "))).unwrap()).collect();
    let got: Vec<&str> = out.stdout.lines().collect();
    assert_eq!(got[0].trim(), format!("{} scenes", picked.len()));
    assert_eq!(&got[1..], &want[..], "{}", out.stdout);
    // The executable draws the same pictures (all the scenes of `canvas.sq`, as the driver asks for them by name).
    let built = native(&pkg, &picked);
    assert_eq!(built.replace("\r\n", "\n"), out.stdout.replace("\r\n", "\n"), "native scenes differ from the interpreter's");
    let _ = std::fs::remove_dir_all(&pkg);
}

/// `examples/snake` (the page program of the browser test `the_snake_example_draws_and_answers_keys`), driven with scripted keys and a pad: the interpreter and the executable
/// print the same lines.
#[test]
fn the_snake_example_answers_scripted_keys_and_a_pad_on_the_page_for_tests() {
    let pkg = game_package("snake", "snake");
    let out = common::siq_in(&pkg, &["run", "src/main.sq"]);
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
    let want = "title true head false puts 1\nstart head true sound true\npaused head false\nresumed head true\npad start paused head false\ntitle Siqod Snake best none status hidden none\n";
    assert_eq!(out.stdout.replace("\r\n", "\n"), want);
    assert_eq!(native(&pkg, &[]), want, "native differs from the interpreter");
    let _ = std::fs::remove_dir_all(&pkg);
}

/// The whole sequences of the browser tests of the three games on the fake page, natively (5.5e4a): the CPU renderer draws a 640 by 480 frame in milliseconds in an executable and in
/// seconds on the interpreter (the platformer's first frames take 90 seconds there), so these run natively only. The lines are those the browser tests expect (`web.rs`), and the CRC-32 of a
/// picture the page holds is the renderer's, the same on Windows and Linux.
#[test]
fn the_snake_plays_its_whole_browser_sequence_on_the_page_for_tests_natively() {
    let pkg = game_package("snake", "snake_full");
    let out = native(&pkg, &[]);
    assert_eq!(
        out,
        "title crc 840757506\ntitle=true;start=true;right=true;down=true;paused=true\ntitle=true;start=true;down=true;paused=true\n",
    );
    let _ = std::fs::remove_dir_all(&pkg);
}

#[test]
fn the_breakout_plays_its_whole_browser_sequence_on_the_page_for_tests_natively() {
    let pkg = game_package("breakout", "breakout_full");
    // The rules pass their own tests, as in the browser test.
    let rules = common::siq_in(&pkg, &["test", "src/game.sq"]);
    assert_eq!(rules.status, 0, "{}{}", rules.stdout, rules.stderr);
    let out = native(&pkg, &[]);
    assert_eq!(
        out,
        "title crc 2787516970\ntitle=true;serve=true;touch=true;right=true;play=true;score=true;paused=true;resumed=true\nfinal Play score 10 lives 3 level 1 bricks 49 paddle 262 ball 161,184\ntitle=true;serve=true;right=true;play=true;paused=true\n",
    );
    let _ = std::fs::remove_dir_all(&pkg);
}

#[test]
fn the_platformer_plays_its_whole_browser_sequence_on_the_page_for_tests_natively() {
    let pkg = game_package("platformer", "platformer_full");
    let rules = common::siq_in(&pkg, &["test", "src/game.sq"]);
    assert_eq!(rules.status, 0, "{}{}", rules.stdout, rules.stderr);
    let out = native(&pkg, &[]);
    assert_eq!(
        out,
        "first crc 3710812920\nstart=true;run=true;ground=true;jump=true\nfinal frame 16 x 16068 y 36310 vx 420 vy -1066 ground false cam 0 coins 0 deaths 0 jumps 1 won false best 0\nstart=true;run=true;ground=true;jump=true;landed=true;back=true\n",
    );
    let _ = std::fs::remove_dir_all(&pkg);
}

/// A program that makes a page for tests may call the page's functions where none is installed: they fail when reached, on the executable as on the interpreter (a program that never
/// makes one is still refused at build time: `page_functions_are_for_wasm_only` of `web.rs`).
#[test]
fn a_page_function_called_without_a_page_for_tests_fails_when_reached_natively() {
    let pkg = common::scratch("web-fake-reached");
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    std::fs::write(pkg.join("siq.toml"), MANIFEST).unwrap();
    let src = "use std.web\n\npub fn main() !web !io {\n    let pg = web.fake()\n    with web = pg {\n        web.log(\"inside\")\n        print(\"logged {pg.console().len()}\")\n    }\n    web.log(\"outside\")\n}\n";
    std::fs::write(pkg.join("src/main.sq"), src).unwrap();
    let interp = common::siq_in(&pkg, &["run", "src/main.sq"]);
    assert_eq!(interp.status, 101, "{}{}", interp.stdout, interp.stderr);
    assert!(interp.stdout.starts_with("logged 1\n") && interp.stderr.contains("`web_log`") && interp.stderr.contains("extern \"host\""), "{}{}", interp.stdout, interp.stderr);
    let exe = pkg.join(if cfg!(windows) { "reached.exe" } else { "reached" });
    let built = common::siq_in(&pkg, &["build", "src/main.sq", "-o", exe.to_str().unwrap()]);
    assert_eq!(built.status, 0, "{}{}", built.stdout, built.stderr);
    let o = common::run_exe(&exe, &[]);
    let (out, err) = (common::text(&o.stdout), common::text(&o.stderr));
    assert_eq!(o.status.code(), Some(101), "{out}{err}");
    assert!(out.starts_with("logged 1\n"), "{out}{err}");
    assert!(err.contains("the function of the page `web_log`") && err.contains("runs only on `--target wasm`"), "{out}{err}");
    // The unused page function is no reason to refuse a program that never makes a page for tests.
    let plain = "use std.web\n\nfn main() !web {\n    web.log(\"hi\")\n}\n";
    std::fs::write(pkg.join("src/plain.sq"), plain).unwrap();
    let refused = common::siq_in(&pkg, &["build", "src/plain.sq", "-o", exe.to_str().unwrap()]);
    assert_ne!(refused.status, 0);
    assert!(refused.stderr.contains("exists only on `--target wasm`"), "{}", refused.stderr);
    let _ = std::fs::remove_dir_all(&pkg);
}
