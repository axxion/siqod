# Topic: input (game controllers)

`std.input`: gamepads in one model on every system, pure Siqod (the same on the interpreter and natively). A pad has the standard layout (A B X Y, shoulders, two triggers 0.0 to 1.0, two sticks -1.0 to 1.0, d-pad, back and start, stick clicks), a dead zone, hot-plug events and rumble; up to four pads by number. A backend reads the system's pads once a frame and hands them to a `Pads`; the game asks the `Pads`. Windows reads XInput (`std.input_win`, `!ui`); `input.fake()` is the backend for tests; the browser reads the Gamepad API (`std.input_web`, `!web`); Linux reads the evdev nodes (`std.input_evdev`, `!ui`); `std.input_map` is the mapping table (SDL's database lines), the decoder of evdev records and remapping, pure; macOS, iOS, Android and GameInput are planned (5.9b3).

```siqod run
var pads = input.pads()
var fake = input.fake()
fake.plug(0)
fake.press(0, input.A)
fake.axis(0, input.LX, 0.6)
fake.poll(mut pads)
let p = pads.pad(0)
print(p.pressed(input.A))
print((p.left().0 * 100.0).round().to[Int]())
for e in pads.events() {
    print("{e.pad} {e.kind} {e.button}")
}
fake.release(0, input.A)
fake.unplug(0)
fake.poll(mut pads)
print(pads.connected())
```

```output
true
50
0 1 -1
0 3 0
0
```

```
model     input.pads() -> Pads (4 pads)   pads.pad(i) -> Pad   pads.connected()   pads.first() (-1: none)   pads.events() of the last poll
pad       p.connected  p.down(b)  p.pressed(b) (went down this poll)  p.released(b)  p.left() p.right() -> (x, y)  p.lt p.rt  p.dpad_x() p.dpad_y()  p.any_down()
buttons   input.A B X Y LB RB BACK START GUIDE LS RS UP DOWN LEFT RIGHT   input.button_name(b)   any pad: pads.any_down(b) pads.any_pressed(b)
events    e.pad  e.kind = input.CONNECTED | DISCONNECTED | PRESSED | RELEASED   e.button (-1 for a plug)
zones     pads.set_dead_zone(zone, radial)  pads.set_trigger_zone(zone)   input.dead_zone(x, y, zone, radial) -> (x, y)   default radial 0.2, triggers 0.05
rumble    pads.rumble(i, low, high) (0.0 to 1.0; applied at the next poll where the pad has motors)
windows   use std.input_win   input_win.poll(mut pads) !ui    once a frame, in the frame closure of window.frame_loop
browser   use std.input_web   input_web.poll(mut pads) !web   once a frame, in the frame closure of web.frame_loop; standard-mapping pads only
linux     use std.input_evdev   var ev = input_evdev.open()   input_evdev.poll(mut ev, mut pads) !ui   once a frame; /dev/input watched with inotify; rumble through FF_RUMBLE; Guide is BTN_MODE
          ev.describe(slot) -> "name (guid) mapping from user|db|generic"   ev.dev(slot) -> Opt[input_map.Dev]   ev.rebind(slot, output, bind)   ev.mappings() -> Str   ev.add_mappings(text)   ev.add_database(sdl_lines)   input_evdev.close(mut ev)
          input_evdev.save_mappings(store, ev)   input_evdev.load_mappings(store, mut ev)   (std.save slot `pad_mappings`)
mapping   use std.input_map   input_map.db() (built-in: Xbox 360/One/Series, DualShock 4, DualSense, Switch Pro, Steam Deck)   db.add_text(lines, "Linux")   db.pick(caps)   input_map.parse_line(line) -> Res[Map, Str]   map.apply(dev) -> input.Raw
          sources b3 (button)  a2 +a2 -a2 a2~ (axis, half, inverted)  h0.4 (hat 0, mask 1 up 2 right 4 down 8 left)  k130 (evdev key, hex)  e2 (evdev axis, hex)   map.set(output, input_map.button(i) | axis(i, half, invert) | hat(i, mask))   input_map.detect(before, after) -> Opt[Bind]   bind.text()
          decoder: input_map.evdev(caps, map, source) .feed(type, code, value) .feed_bytes(bytes of 24-byte input_event records) .raw()   input_map.event_bytes(type, code, value)   input_map.ff_rumble(id, low, high)
browser2  var m = input_web.mapped()   m.add_database(line)   input_web.poll_mapped(mut pads, mut m)   guid input_map.web_guid(vendor, product)   a pad with no line is left out; m.dev(slot) m.rebind(slot, output, bind) m.mappings()
tests     fake = input.fake()   fake.plug(i) unplug(i) press(i, b) release(i, b) axis(i, input.LX|LY|RX|RY|LT|RT, v)   fake.poll(mut pads)   fake.rumbled(i)
backend   pads.begin()  pads.feed(i, input.Raw{connected, buttons (bit b), lx, ly, rx, ry, lt, rt})  pads.take_rumble(i)  pads.due(i)
```

- Sticks follow the browser: x is positive to the right and y positive DOWN. The dead zone is radial by default (the stick's distance from the middle: a diagonal is as sensitive as a straight push) and the rest of the range is spread over 0.0 to 1.0, so there is no jump at the edge; `set_dead_zone(z, false)` judges each axis alone.
- `pressed`, `released` and the events are for one poll: call the backend once a frame (and in a window's frame closure, not in an event handler). Buttons held when a pad is plugged in count as pressed in that poll.
- A pad that is not there reads as not connected with every value zero. On Windows an empty slot is probed once a second, so a plugged-in pad is found within a second; one pulled out is noticed at the next poll.
- Linux: a node is a pad with an X and a Y axis and a joystick-range button. Its mapping comes from your lines (`add_mappings`, `add_database`), then the built-in ones (kept only when the pad has every key and axis they name), then the codes the kernel documents for gamepads; Guide is `BTN_MODE`. A node that cannot be opened (not in group `input`) is skipped and tried again when its permissions change. Remapping: `input_map.detect(before, after)` of `ev.dev(slot)` tells the control a player moved, `ev.rebind` makes it an output, `save_mappings` keeps it with the pad's guid. Not exercised on real pads: the built-in lines follow the drivers' documented codes, and rumble (EVIOCSFF) is tried only on a virtual pad (uinput).
- The usual shape is a frame closure that polls and then acts on `pads` (state in a `var` the closure changes, or a `Shared`); window event handlers are for keys and the mouse.
- A variable called `input` is fine in a program that does not name the module (`input.pads(`, `input.fake(`, `input.Pad`, or `use std.input`); the module is linked only then.
- Games use it like this: `examples/snake` (the d-pad or the left stick turns, A starts, Start pauses) and `examples/breakout` (the d-pad or the stick moves, A launches, Start pauses, rumble when a life is lost); `examples/audio_test` shows every button and axis of a pad.
