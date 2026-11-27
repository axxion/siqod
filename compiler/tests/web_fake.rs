//! The page for tests (5.5e4): `with web = web.fake() { ... }` (`compiler/std/web_fake.sq`) makes `std.web`, `std.web_task`, `std.input_web` and `std.audio_web` work on a
//! page in memory, on the interpreter, with no browser, so these tests really run on every host (`tests/web.rs` skips without a Chromium-family browser). What they hold
//! the fake to:
//!   - the functions one at a time (`tests/web_fake/basics.sq`: the tree and its selectors, timers on a clock the test moves, frames, events going up to the window, `fetch`
//!     answers, storage and history, canvases, clipboard, media queries, fullscreen, tasks);
//!   - the page programs of the browser tests (`tests/web/*.sq`) driven with the same events, with the lines the browser tests expect: the counter, `services`, pointers,
//!     the resizing canvas, input, frames and tasks, pads and sound;
//!   - the golden scenes of `gfx` on canvases: the CRC-32 of the pixels the page holds is the golden picture's, as in the browser;
//!   - the snake example (`examples/snake`) driven by scripted keys and a pad, a short sequence (each frame of the CPU renderer takes about two seconds on the interpreter).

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
    let _ = std::fs::remove_dir_all(&dir);
    out.stdout.replace("\r\n", "\n")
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
    let _ = std::fs::remove_dir_all(&pkg);
}

/// `examples/snake` (the page program of the browser test `the_snake_example_draws_and_answers_keys`), driven with scripted keys and a pad.
#[test]
fn the_snake_example_answers_scripted_keys_and_a_pad_on_the_page_for_tests() {
    let pkg = common::scratch("web-fake-snake");
    copy(&common::root().join("examples/snake"), &pkg, &[]);
    // The page program is `src/main.sq`; the driver takes its place and uses the page's program as a module.
    std::fs::copy(pkg.join("src/main.sq"), pkg.join("src/page.sq")).unwrap();
    std::fs::write(pkg.join("src/main.sq"), read("compiler/tests/web_fake/snake.sq")).unwrap();
    let manifest = std::fs::read_to_string(pkg.join("siq.toml")).unwrap().replace("allow = [\"web\", \"audio\", \"ui\"]", "allow = [\"io\", \"web\", \"audio\", \"ui\"]");
    std::fs::write(pkg.join("siq.toml"), manifest).unwrap();
    let out = common::siq_in(&pkg, &["run", "src/main.sq"]);
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
    assert_eq!(
        out.stdout.replace("\r\n", "\n"),
        "title true head false puts 1\nstart head true sound true\npaused head false\nresumed head true\npad start paused head false\ntitle Siqod Snake best none status hidden none\n"
    );
    let _ = std::fs::remove_dir_all(&pkg);
}
