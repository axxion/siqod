# Topic: web (the browser)

`std.web` (effect `!web`; `[caps] allow = ["web"]`; `siq build game.sq --target wasm --web` writes `game.wasm`, `game.js`, `game.html`): the page from Siqod, for pages and games. The functions are `extern "host"` imports of the host `game.js`: the interpreter runs them only on a fake page (below), and one reached with none fails; a handler is a closure the page calls back, one at a time, each to its end, and `main` may end while they live. Closures capture by value: state shared by handlers is a `Shared[Int]`. A game is the same code as in `std.window` (`siq topic window`): `frame_loop(|dt|)`, `fixed_step(hz, update, draw)`, the same event accessors. Tests: `web.rs` drives the page in a headless Chromium-family browser (skipped without one), `web_fake.rs` on the fake page.

```
dom       web.body() query(sel) -> Opt[Element] create(tag)   el.append(child) remove() clear() set_text(s) text() set_attr(k, v) attr(k) -> Opt[Str] set_prop(k, v) get_prop(k) set_style(k, v) focus()
canvas    web.canvas(w, h)   el.put_pixels(cv.pixels(), w, h, x, y)   (a gfx.Canvas shows in a page)
events    el.on("click", || ...)  web.window_on("keydown", ..)  web.document_on("keyup", ..)   web.prevent_default()
timers    web.set_timeout(ms, f) set_interval(ms, f) request_frame(f) -> Int   web.clear_timer(n)   web.now()
loops     web.frame_loop(|dt| ..) -> Int (dt seconds, at most 0.25)   web.fixed_step(hz, |step| .., |alpha| ..)   web.frame_time() (ms)
network   web.fetch(url, |r| ..)  web.send(method, url, body, |r| ..)   r.status (0: not made, body is the reason) r.body   `fetch` and `send` take no headers: `web.fetch_with(web.request(method, url).header("Authorization", "Bearer " + token), |r| ..)` does (a token goes there, not in the query string); more, abort, delegation, sockets, uploads: `siq topic web2`
storage   web.storage_get(k) -> Opt[Str] storage_set(k, v) storage_remove(k)   location() push_state(url) replace_state(url) set_title(s) log(s) error(s)
```

## Events (read inside the handler)

```
keys      event_key() ("a", "ArrowLeft", " ") event_code() ("KeyA": the key, not the letter) event_repeat()   ctrl shift alt meta in current_event()
pointer   event_pointer_id() event_pointer_type() ("mouse" "touch" "pen"; event_pointer_kind() 0 1 2) event_button() event_buttons() (mask 1 2 4) event_pressure() 0.0..1.0
place     event_x() event_y(): canvas pixels (a canvas of 640 wide shown at 320 CSS pixels gives 0..640), for other elements CSS pixels from the corner
          event_css_x() event_css_y(): CSS pixels from the corner   event_device_x() event_device_y(): device pixels (CSS x device_pixel_ratio())
wheel     event_wheel() -> (across, down) in the unit of wheel_mode (0 pixels, 1 lines, 2 pages: current_event().wheel_mode)
mouse     event_movement() -> (dx, dy): pixels since the last event, also under pointer lock
touch     event_touches() event_changed_touches() -> List[Touch{id, x, y}] (canvas pixels)   el.capture_pointer(id)
text      event_text() (an input method's text: "compositionend", "input")   current_event().composing   event_clipboard_text() in "paste"   set_clipboard_data(s) in "copy"
any       current_event() -> Event{kind key code repeat button buttons pointer_id pointer_type pressure primary x y css_x css_y device_x device_y dx dy wheel_x wheel_y wheel_mode text composing ctrl shift alt meta touches}   event_int(name) event_float(name) event_str(name)
```

## Screen, pointer lock, clipboard

```
size      web.window_size() screen_size() -> (w, h) CSS pixels   device_pixel_ratio() / scale_factor() (2.0 on a dense display or a zoomed page)
1:1       canvas.follow_client_size(|| ..): at the start and at each change of the canvas's size its width and height become the device pixels of its box (give it a CSS size:
          a canvas with none is as large as its pixels), then the handler draws at event_device_size() -> (w, h) and puts the picture; event_size() is CSS pixels
          el.on_resize(|| ..) only reports   web.on_media("scale", || ..) runs when the ratio changes (another display, zoom)
scheme    web.color_scheme() -> "dark" | "light"   web.on_color_scheme(|| ..)   web.media_matches("(prefers-reduced-motion: reduce)")   web.on_media(query, ..) event_matches()
lock      el.request_pointer_lock()   exit_pointer_lock()   pointer_locked()   document_on("pointerlockchange" | "pointerlockerror")
fullscr   el.request_fullscreen()   exit_fullscreen()   is_fullscreen()   document_on("fullscreenchange" | "fullscreenerror")
clipboard web.clipboard_write(text, |c| ..) clipboard_read(|c| ..)   c.ok c.text
```

Lock, fullscreen and the clipboard are answered only while a person's click or key is being handled (and the clipboard on `https` or `localhost`): a page that asks at another time gets the `...error` event, `ok` false, or, when the browser asks for permission nobody sees, no answer at all (the handler does not run). Ask in the click handler; read `pointerlockchange` for whether it took. Paste and copy events need none of that: they carry the text.

## Waiting in a task (`std.web_task`)

`std.task` (`siq topic tasks`) is driven by the page: `main` that waits is a task, and the page calls the module's `host_drive` after each event. `use std.web_task` gives the waits of a task for the page, so a loading screen or a level is straight code: `web_task.next_frame() -> Float` (seconds), `wait(ms)`, `fetch(url) -> Response`, `send(method, url, body)`, `clipboard_read()`, `clipboard_write(text)`; each is `!web !async`. Give task bodies a result (`-> Int`): a body `||->()` that waits would make every handler a frame and the build refuses it. Not linked into a page that does not use it.

```
fn load(out: web.Element) -> Int !web !async {
    let r = web_task.fetch("level.txt")
    out.set_text("level of {r.body.len()} bytes")
    web_task.next_frame()
    1
}
```

## Tests without a browser

`with web = web.fake() { }` (`siq api std.web_fake`) puts a page in memory in place of the browser, on the interpreter and in an executable (`siq run`, `siq build`): `std.web`, `web_task`, `input_web` and `audio_web` work on it, deterministically, and the test moves its clock and sends its events.

```
let page = web.fake()
with web = page {
    main()                            // the page's program registers its handlers
    page.key_down("ArrowRight")       // events go up from the element to the document and the window
    page.click("#go")  page.pointer("pointerdown", "#game", 10.0, 5.0)  page.dispatch(sel, web_fake.event("wheel").num("deltaY", 3.0))
    page.advance(1000)  page.frame()  page.frames(60)   // time passes only here: timers, frames, fetch answers run in order
    page.answer("/scores", 200, "[]")   // scripted fetch; also set_media(q, b) set_scale(r) resize_window(w, h) set_pad(..) set_storage(k, v)
    print(page.text("#score"))  page.attr(sel, k)  page.dump()  page.storage(k)  page.console()
    let px = page.canvas("#game").unwrap()   // the Buf[U32] put there: gfx.Image { width: w, height: h, px: px }.to_rgba()
}
web_task.run_fake(page, || { ... })   // tasks that wait: the page's time passes while they wait
```

No layout (a canvas has its pixels' size, other elements 0 by 0, the `px` size their style gives, or `resize_element`), no HTML parsing. `dispatch` events are a script's, no gesture of a person: fullscreen and pointer lock are refused for them as in a browser; `click`, `key_down`, `pointer` and `touch` are gestures. The CPU renderer on the interpreter is slow (a 640 by 480 frame takes seconds): test a game's whole play natively (`siq build`, milliseconds a frame). Natively a page function that is reached with no fake installed traps (`runs only on --target wasm`); a program that never makes a fake is still refused at build time.

## Notes

- One-shot handlers (`set_timeout`, `request_frame`, `fetch`, clipboard) give their slot back when they ran (`web.handler_slots()` counts the live ones); a timer cleared before it ran keeps its slot.
- Not there yet: `std.http` over `fetch`, a debugging-protocol driver. `time.sleep` blocks the page; wait with `web_task.wait`.
