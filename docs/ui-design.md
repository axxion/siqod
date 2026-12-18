# The user interface: `gfx` and `ui`

Design of task 5.6 (`docs/tasks.md`), version 0.1, 2026-11-15. It decides the programming model, the renderer, layout, text, accessibility, the platform backends, testing, tooling and budgets, and says what each decision rests on. Sources are numbered `[n]` and listed at the end; a claim without a number is this document's own reasoning. Nothing here is implemented; the staged plan is 5.6a to 5.6z in `docs/tasks.md`.

Markers as in `docs/design.md`: **[open]** not yet decided, **[measure]** to be validated by a benchmark.

## 0. Decisions for the user

Six decisions are the user's. Each has a recommendation, the alternative, and what each costs. Work up to and including 5.6f does not depend on D3 to D6.

| | Decision | Recommended | Alternative | Cost of the recommendation | Cost of the alternative |
|---|---|---|---|---|---|
| D1 | Programming model | **A frame loop**: the program owns `while ui.frame(){ ... }`, widgets are calls that return their event (`if ui.button("+"){n+=1}`), state is ordinary variables, two-way binding is a `mut` argument (`ui.input("Name",mut draft.name)`). The library keeps a retained tree behind it (§3). | The Elm architecture: `Model`, `enum Msg`, `update`, a pure `view` returning a tree value. | The body runs twice per input event and must not act outside event branches (a rule the compiler cannot check). The view is not a pure function. | 1.7x the tokens on the realistic screen (521 against 307, §3.9), 2.5x on the counter (69 against 28), and forms cost three places per field. In return: `view` provably pure, every state change in one exhaustive `match`, messages replayable. |
| D2 | Two small language additions | **`!ui` as an effect** and **`with expr{ ... }` as a scope statement** (the expression's `exit` runs on every way out of the block), used for containers: `with ui.row(){ ... }` (§3.3, §3.10). | No language change: `ui.row()` ... `ui.end()`. | One effect name, one statement form (the keyword and the parse exist; today `with` lowers to a plain block). | Unbalanced `end` calls compile and fail at run time: the one class of mistake in this model the compiler would not catch. 11 tokens per container instead of 10. |
| D3 | Text engine | **Own engine everywhere** (font parser, shaper, bidi, line breaking, rasterizer, a bundled OFL font), with runs it cannot shape yet handed to the platform's text API where one exists (DirectWrite, Core Text, Android `Canvas.drawText`, the browser's `fillText`) (§6). | The platform's text engine wherever there is one; own engine only on Linux, embedded and in tests. | The largest single cost of the project: about 12,000 lines to the point where Latin, Greek, Cyrillic, bidi and simple OpenType work, about 45,000 for HarfBuzz-class coverage (§6.1). A bundled font is foreign data (150 to 300 KB). | Four engines with four sets of metrics: the same program lays out differently per platform, golden images are per platform, and a model cannot predict what it gets. An own engine is still needed for Linux, embedded and deterministic tests. |
| D4 | The browser | **Canvas**: the same renderer as everywhere, with a mirrored ARIA tree and a real `<textarea>` under the caret for input (§8.6). | A DOM backend: `ui` nodes become elements laid out by CSS. | No text selection outside inputs, no find-in-page, nothing for search engines to index; the font is downloaded with the app. `ui` is for applications; pages meant to be read and indexed use `web` (5.5) directly. | A second renderer and a second layout engine whose results differ from every other platform; twice the testing. Could be added later (5.6y) without changing programs. |
| D5 | Android without Java | **`siq` writes a small `classes.dex` itself** (a fixed set of trampoline classes, about 15 classes, no Java source and no Java tool) once an app needs text input, TalkBack or the back gesture (§8.4). | Stay at `NativeActivity` with no bytecode at all. | The app then contains Dalvik bytecode (`hasCode` true). "No Java in the pipeline" stays true; "no Java in the product" does not. | No composing text (no CJK, no autocorrect, no swipe typing), no screen reader, no predictive back on target SDK 36: these exist only behind Java classes that must be subclassed [38][39][41][44]. Not shippable as an app. |
| D6 | Look | **One own look on every platform** (one theme, light and dark, the platform's conventions for behaviour: scrolling physics, back, text-selection handles, shortcuts). | Imitate each platform's widgets, or wrap the real ones. | Apps do not look native. | Wrapping needs six widget sets with six behaviours and Java/Objective-C class definitions for every widget; imitation is a moving target per OS release (§2.3). |

**Decided by the user (2026-11-15):** D3 own text engine everywhere; D4 canvas in the browser (the DOM backend stays optional, 5.6y: one renderer and one layout on every platform is what lets a model predict its result, and pages meant to be read and indexed are written with `web`); D5 `siq` writes the small `classes.dex`; D6 one own look. D1 and D2 are decided by the numbers of 5.6b (the frame loop and `with expr{ }` unless the models write the Elm shape more reliably).

Two matters are not decisions but limits; they are listed in §12.1 because the vision as stated cannot be met there: the App Store demands artefacts that only Apple's tools make, and shaders must be handed to system compilers in their own languages.

## 1. What Siqod gives and what it forbids

The design follows from the language, so the facts first. Those marked *missing* were found while reading the compiler and are prerequisites (5.6c).

- **Values, no stored references** (design §4). A widget cannot hold a pointer to the state it edits; a callback cannot capture a variable and change it (closures capture copies). `Ref[T]`, `Weak[T]` and `Shared[T]` are names in the type checker without an implementation (`selfhost/src/types.sq`); the design must not need them.
- **`mut` arguments** are the one way to change a caller's value, visible at the call site. A function type carries no parameter modes (`Ty.TFn(params, ret, effects)`), so a closure cannot take `mut` either: *missing*, and not needed by this design.
- **Effects are capabilities** (design §6). What a screen may do shows in its signature; private functions have them inferred.
- **No `await`, stackless tasks** (design §7). A function that waits is a state machine the scheduler steps. A program that sits in `ui.frame()` is therefore a value the platform's event loop can step from a callback: the same source runs where the program owns the loop (desktop) and where the system does (Android, iOS, the browser), without threads and without rewriting `main` as callbacks.
- **No default arguments, no overloading** (design §15). Options are a struct or a chain.
- **No float from an integer literal.** Sizes in the API are `Int` logical points wherever whole numbers do; `ui.w(80)` is right the first time, `ui.w(80.0)` would be a repair round.
- **FFI today**: `extern "c"` calls with numbers, `Ptr` and pointers to `@layout(c)` structs, on Windows, Linux, macOS and Android. *Missing*: functions C can call (`@export` is a known attribute without code behind it), calls through a function pointer (COM and JNI are tables of them), structs passed and returned by value (`CGRect`, `NSRange`), one symbol under several prototypes (`objc_msgSend`), frameworks as `@link` targets.
- **Buffers**: `Bytes` is immutable and a `List` element is 8 bytes. `Buf[T]` (5.6c2, `docs/design.md` §3) is the mutable packed buffer a framebuffer, a glyph atlas and vertex data need: every fixed-size number type, copy-on-write, one memory with `Bytes` for `U8`.
- **`with value { }`** is a scope statement (5.6c1, design §6): the value's `exit` (the prelude trait `Scope`) runs on every way out of the block. **`with name = value { }`** parses and lowers to a plain block; effect replacement in tests (design §6) is there since 5.6c7 for `fs`, `net` and `time`. `comptime embed("path")` (5.6c3, design §9) gives a file's bytes as `Bytes`, in the image.
- **wasm** refuses `Ptr`, C functions and SIMD vectors, and has no browser host (5.5).
- **The scheduler owns its wait** (one `poll` over sockets and timers, `std.task`). *Missing*: a mode in which a host loop drives it, and cancelling a task.

## 2. How the serious options work and where they fail

### 2.1 Programming models

| Model | How it works | Where it fails | For Siqod |
|---|---|---|---|
| Immediate mode (Dear ImGui, egui) | The program calls widget functions every frame; a call draws and returns the interaction. State is the program's own variables. Interaction is resolved against the previous frame's rectangles [2]. | Layout: a widget's size is needed before its content is known, so egui guesses and corrects a frame later, "producing occasional flickering" [1]. Identity is a hash of labels and parent scopes; two equal labels are "the most common user mistake" in Dear ImGui [4]. Layout runs every frame (1 to 2 ms in egui [1]). | The authoring side fits value semantics exactly: no stored reference anywhere. The layout failure belongs to drawing during the call, which a retained tree behind the calls removes (§3.2). |
| Elm architecture (Elm, Iced) | Model, messages, `update`, a pure `view` [10]. | Verbose: a message type and a dispatch arm per interaction [12]; components with their own model and update are discouraged by Elm's own guide ("a recipe for disaster") [11]. | Works with today's language. Costs tokens (§3.9). The alternative of D1. |
| React | Components re-run; hooks keep state by call order; effects with dependency lists. | Rules the compiler does not check: hooks only at top level [7]; stale closures and wrong dependency lists [9]; index keys cause "subtle and confusing bugs" [8]. | Every one of these failures comes from closures that outlive a render and from caches of derived state. Value semantics has neither. |
| Jetpack Compose | Functions that emit UI; a compiler plugin memoizes by call site and skips unchanged calls. | Skipping depends on "stability"; `List`, `Set` and `Map` count as unstable [5]; `remember` loses state on configuration change; side-effect APIs "can be easily overused" and wrong keys "cause bugs" [6]. Official advice is to hoist state out of composables [5]. | Emitting calls with ordinary `if` and `for` is the same authoring style as immediate mode; the failures are all in the memoization, which Siqod does not need: re-running the whole body is cheap and values compare by content. |
| SwiftUI | A tree of value-type views; identity by position and type or by explicit `id`; state lives in wrappers attached to identity; `$x` is a stored binding. | Identity changes silently drop state; index ids "could cause a bad bug" [13]. Bindings are stored references. | A binding cannot exist in Siqod; a `mut` argument for the length of a call can. |
| Xilem | A view tree is rebuilt each cycle, diffed, and applied to a retained widget tree; events travel down an id path with mutable state; `lens`/`Adapt` nodes project state for components [12][14]. | Alpha [14]; adapters are the hard part of the design. | The retained tree behind a rebuilt description is the architecture taken here. With the frame loop no adapter is needed: a component is a function with a `mut` parameter. |
| Slint | A separate language compiled ahead of time; logic in a host language [15]. | A second language to learn and to keep in step. | Rejected: one language, and its MCU renderer is the lesson taken for embedded (§8.7). |
| Fine-grained signals (Solid, Dioxus signals), Makepad's DSL | Mutable cells with subscriber lists; a DSL with live reload. | Signals are shared mutable cells. | Not expressible without `Ref`; rejected. |

**Evidence about models writing UI code.** No published benchmark compares models across native toolkits; the nearest are web-only (Design2Code: models fail mostly at layout [34]; Web-Bench: the best model passed 25.1% first try on sequential web tasks [35]). So nothing external decides D1, and the plan measures it (5.6b) before the library is built on it.

### 2.2 Rendering

- **Own renderer everywhere** (Flutter, egui, Slint, Makepad): one behaviour, at the cost of bridging text input, accessibility and platform conventions by hand. Flutter's Impeller compiles a fixed set of fewer than 50 shaders ahead of time to avoid compiling at run time, and has no software backend [17][18].
- **Sparse strips** (Vello CPU and Vello Hybrid): paths become runs of coverage on the CPU; the GPU only composites them, needs vertex and fragment shaders only, and so runs on WebGL2-class hardware; the CPU renderer shares the same front end [22]. The original compute-shader Vello needs compute-capable GPUs [22]. tiny-skia shows the size of a CPU rasterizer: about 14,000 lines and 200 KiB, against about 370,000 lines for Skia [23].
- **GPU APIs.** WebGPU reaches 88.6% of browsers, WebGL2 97.3% [24][25]. On Android 8.85% of devices have no Vulkan and 98.1% have OpenGL ES 3.0 or later [26]. Vulkan on Linux takes libwayland's `wl_display*` or `xcb_connection_t*` [29], so a GPU surface there needs the system's client libraries.
- **Shaders.** Metal, Direct3D (through `d3dcompiler_47.dll`, part of Windows since 8.1 [28]), WebGPU and GLES all compile source text at run time [27][28]; only Vulkan wants a binary (SPIR-V).

### 2.3 Native widgets

wxWidgets wraps native controls where they exist and falls back to its own set elsewhere [19]; .NET MAUI maps a virtual view to a different native control per platform [20]; libui has had no commit since January 2021 [21]. On Android and Apple systems a widget is a class to be subclassed and a listener an interface to be implemented, in Java or Objective-C; there are no widgets on Linux without a third-party toolkit, none in the browser but the DOM, none on a microcontroller. A wrapper would be six libraries with six behaviours behind one API, and a model could not know what its code looks like.

### 2.4 Text

A text stack is a font parser, a rasterizer, a shaper, and the Unicode algorithms for bidirectional text (UAX #9), line breaking (UAX #14) and segmentation (UAX #29). HarfBuzz has ten shaping models (default, Arabic, Hebrew, Indic, Khmer, Myanmar, Thai/Lao, Tibetan, Hangul, the Universal Shaping Engine) [30]. Sizes: HarfBuzz about 80,000 lines; rustybuzz, its Rust port, about 23,000 (17,000 without tables) passing 2,221 of 2,252 of HarfBuzz's tests; swash (parsing, scaling, hinting, color glyphs, some shaping) 23,000; unicode-bidi 4,000; ICU's data alone is over 20 MB [31][32][33]. Color emoji come in three formats by vendor: Apple `sbix` (PNG bitmaps), Google `CBDT/CBLC` (PNG) and `COLR` v1, Microsoft `COLR/CPAL` [32].

What systems provide: Windows DirectWrite (COM: layout, shaping, fallback), Apple Core Text (a C API), the browser (`fillText`, `measureText`). Android's NDK gives font *files* (`AFontMatcher`, `ASystemFontIterator`, API 29) and no shaping [36]; shaping is behind Java (`Paint`, `Canvas`). Linux has no system text API. So an own engine is unavoidable for Linux, embedded and Android without Java, and the question of D3 is only whether to use it everywhere.

### 2.5 Accessibility

Every platform wants a tree of nodes (role, name, value, bounds, actions) and a stream of changes: UI Automation providers on Windows (COM interfaces answered from `WM_GETOBJECT`), `NSAccessibility` on macOS, `UIAccessibility` on iOS, AT-SPI2 over D-Bus on Linux, `AccessibilityNodeProvider` on Android (an abstract Java class [39]), ARIA in the browser. AccessKit's design is the one to copy: the toolkit pushes a full tree once and then incremental updates; adapters translate; it suits immediate-mode toolkits provided ids are stable [45]. Compose and egui both show that the same tree serves tests: Compose's semantics tree is "understandable for Accessibility services and for the Testing framework" [6], and egui's test library queries widgets through AccessKit nodes and refuses inputs without a name [3]. Flutter's web accessibility is off until the user asks for it [16]; that is a mistake not to repeat.

### 2.6 Embedded

LVGL runs in 64 kB of flash and a few kB of RAM, recommending 180 kB and a 48 kB heap, with a draw buffer of one line at least and ten lines recommended [46]. Slint's runtime "fits in less than 300KiB RAM" and can render line by line with one line of pixels as its only buffer [15]. embedded-graphics draws without any buffer [47]. A full RGB565 frame of a 320 by 240 SPI display is 153,600 bytes, more than most microcontrollers have: the renderer must work in bands.

## 3. The programming model

### 3.1 The shape

```siqod
use std.ui
var n=0
while ui.frame(){
ui.text("{n}")
if ui.button("+"){n+=1}
}
```

28 tokens (§3.9). The program is a loop. `ui.frame()` shows what the last turn of the loop described, waits until something happens (input, a finished task, an animation tick, a change of size or theme), and returns `true`; it returns `false` when the application ends. The loop's body describes the whole interface and reacts to events in the same place.

- **State is values the program owns**: local variables, or one struct. Nothing is registered, wrapped or observed.
- **A widget is a call.** It adds a node to the frame's tree and returns what the user did to that widget since the last frame: `Bool` for a button, nothing for a label.
- **Editing is a `mut` argument**: `ui.input("Name",mut draft.name)`, `ui.check("Done",mut item.done)`, `ui.slider("Volume",mut vol,0,100)`. The call site shows what changes, as everywhere in Siqod. This is the argument that decides D1: under value semantics a two-way binding can exist only for the length of a call, and only a model whose widgets are calls has such a moment.
- **A component is a function**: `fn row(mut t:Todo)`, called `row(mut todos[i])`. No adapters, lenses or message mapping; what a component changes is its `mut` parameter, what it reports is its result.
- **Control flow is the language's**: `if`, `match`, `for`. A screen is chosen by matching on state.
- **Effects**: widget calls perform `!ui`; `ui.frame()` also `!async`. A screen's private functions have them inferred; a function that fetches says `!net`, so a signature shows which part of an interface reaches the network.

### 3.2 A retained tree behind the calls

Widget calls do not draw. They build this frame's tree; when `ui.frame()` is called again the library matches the tree to the previous one by identity, lays out, updates the accessibility tree, repaints what changed and presents. This removes immediate mode's layout defect (sizes are known before anything is placed [1]) and gives every retained service: damage regions, cached layout and glyphs, animation, an accessibility tree with stable ids.

**Two passes per event.** When input arrives it is resolved against the tree on screen (what the user saw and touched). The body then runs once with that event: the widget it belongs to returns it. Because state may have changed in the middle of that run, the body runs again with no event, and that second tree is shown. A wake without input (a task finished, an animation tick) is one pass. So:

- The body must be free of actions outside event branches and outside `ui.load` results: anything else runs on every pass. This is Compose's rule ("composables should be side-effect free" [6]) and Dear ImGui's, and the compiler cannot check it. `siq ui check` runs the body twice without events and reports a difference between the two trees or in the program's output (U0101).
- Running the body is cheap by construction: no layout, no drawing, no allocation beyond the nodes. Budget in §10.

### 3.3 Containers and styles

```siqod
with ui.row(){
ui.text("Total")
ui.grow().text("{sum}")
}
```

`with expr{ ... }` evaluates a value, runs the block, and calls the value's `exit` on every way out (the end, `return`, `break`, `?`). `ui.row()` opens a row and gives the value that closes it. The block is a block, not a closure: it reads and changes the variables around it. Containers: `row`, `col`, `stack` (children over one another), `grid(columns)`, `scroll`, `card`, `dialog(mut open)`, `page(key)`. Without D2 the same calls are followed by `ui.end()`.

A style comes before the widget it applies to, as a chain that ends in the widget: `ui.w(80).button("OK")`, `ui.size(20).bold().text("Title")`, `with ui.gap(8).pad(12).col(){ ... }`. Every style function starts a chain from the module and continues one as a method; every widget ends one. So a widget's result is always its own (`Bool`, not a handle to ask), there is no "last widget" to modify, and the common case, no style, costs nothing. Rare options go in a struct, `ui.input_with("Password",mut pw,ui.Input{secret:true,..})`, by the rule of design §16.

### 3.4 Identity, lists and keys

A node's identity is its parent's identity, its kind, its name (the label that accessibility needs anyway) and, among siblings equal in all three, its order. Identity carries what the library keeps per widget: focus, cursor and selection, scroll position, animation state.

- Two same-named widgets in one parent both work (Dear ImGui's collision cannot happen), but swapping them swaps their kept state; `siq ui check` reports duplicates that have kept state (U0102).
- `for i in ui.rows(n)` is the virtualized list: it yields only the indices on screen and scopes each iteration by its index. `for i in ui.each(keys)` scopes by a key from the data, so that reordering keeps each row's state; it is the form for lists that reorder, and U0103 reports a `ui.rows` loop over data whose order changed between frames while a row had focus.
- A loop over a list iterates a copy, and `mut` needs a variable, so `for t in todos{ui.check("",mut t.done)}` is a compile error (the loop variable is not a `var`), not a lost update; the fix is `mut todos[i].done`.
- Removing an element inside the loop that draws it shifts the indices under the rest of that pass. The documented form notes the index and removes after the loop (`var gone=-1`, `if ui.button("Delete"){gone=i}` inside, `if gone>=0{todos.remove(gone)}` after); a mistake here is an index out of range, a trap with a line, not a wrong picture.

### 3.5 Local state

State belongs to the program. A component that needs state of its own takes it as a `mut` parameter (hoisting, which Compose recommends for the same reasons [5]). For state not worth threading, `ui.keep(init)` gives the value kept under the current identity and `ui.put(x)` stores it; kept values disappear with their node.

### 3.6 Data that arrives later

```siqod
match ui.load("users{rev}",fetch){
none=>ui.spinner()
some(err(_))=>if ui.button("Retry"){rev+=1}
some(ok(users))=>for i in ui.rows(users.len()){ ... }
}
```

`ui.load(key,f)` runs `f` once as a task and returns `none` until it has a result, then `some(result)` on every frame. The entry lives as long as frames keep asking for the key: a screen that is left stops asking, the task is cancelled and its result dropped; a new key (`rev` changed, another id) is a new request. There is no handle to hold, no callback, no "is this response still wanted" check: the race between a slow response and a newer request, which every callback model must guard by hand (the `cancelled` flag in the React version of §3.9), cannot be written. `f`'s effects are the caller's, so the function containing this code is `!net`. Actions use the same call under a state flag (`if saving{match ui.load("save{rev}",||save(draft)){ ... }}`, §3.9).

Tasks run on the scheduler of `std.task`: interleaved with the interface at their waits today, on other cores after 5.1c. A long computation inside `f` therefore stalls the interface until 5.1c; one outside `ui.load`, in the body, always does.

### 3.7 Animation

`ui.anim(target)` returns a value that moves toward `target` over the theme's duration and asks for frames while it moves: `let w=ui.anim(if open{240}else{0})`. Widgets animate their own states (press, focus, toggle) through it. `with ui.page(key)` animates between pages when the key changes (forward when a page is entered, back on `ui.back`); a node that disappears is kept by the library for the length of its exit animation, which the retained tree makes possible. The system's "reduce motion" setting sets every duration to zero.

### 3.8 Navigation and lifecycle

Navigation is state: an enum of pages or a flag, matched on in the body. `ui.back(title)` draws the bar and returns `true` for its button, the system's back gesture or key (Escape on desktop, the back gesture on Android and iOS). In the browser `ui.route(mut path)` keeps a `Str` in step with the address bar and history.

`ui.persist(key,mut state)` loads `state` (a `@derive(Json)` value) at the first frame and saves it when it changes and before the system may end the process (Android `onPause`/`onSaveInstanceState`, iOS `applicationDidEnterBackground`, the browser's `pagehide`). While an app is in the background `ui.frame()` does not return.

### 3.9 Measured: tokens

Counted with `tiktoken` `cl100k_base`, the tokenizer of `docs/token-economy.md`. The Siqod programs are in the compact layout and written against the API of this document; the others are idiomatic and counted twice, as formatted and with indentation and blank lines removed (the fairest comparison with Siqod's layout).

Counter:

| | tokens | without indentation |
|---|---|---|
| Siqod, frame loop (§3.1) | 28 | 28 |
| Siqod, tree with `\|mut n\|` handlers (needs modes in closure types) | 43 | 43 |
| Siqod, Elm architecture | 69 | 69 |
| SwiftUI | 58 | 50 |
| Jetpack Compose (activity, no imports) | 67 | 57 |
| React (with `createRoot`) | 85 | 76 |
| egui (eframe) | 89 | 80 |
| Flutter | 122 | 107 |

A realistic screen: a list of users fetched over HTTPS with a loading and a failure state, tap to open, a form with two fields and a disabled-until-valid save button, a POST, back navigation, reload after saving.

```siqod
use std.ui
use std.http
use std.json
@derive(Json,Default)
struct User{
id:Int
name:Str
email:Str
}
enum Err{
Http(http.Err)
Json(json.Err)
}
const API="https://example.com/users"
fn fetch()->Res[List[User],Err]!net{
ok(json.decode(http.get(API)?.text())?)
}
fn save(u:User)->Res[(),Err]!net{
http.post("{API}/{u.id}",json.encode(u))?
ok(())
}
var draft=User.default()
var editing=false
var saving=false
var rev=0
while ui.frame(){
if editing{
if ui.back("Edit user"){editing=false}
ui.input("Name",mut draft.name)
ui.input("Email",mut draft.email)
if saving{
match ui.load("save{rev}",||save(draft)){
none=>ui.spinner()
some(ok(_))=>{
saving=false
editing=false
rev+=1
}
some(err(_))=>{
saving=false
ui.toast("Could not save")
}
}
}else if ui.enabled(draft.name!="").button("Save"){saving=true}
}else{
ui.title("Users")
match ui.load("users{rev}",fetch){
none=>ui.spinner()
some(err(_))=>if ui.button("Retry"){rev+=1}
some(ok(users))=>for i in ui.rows(users.len()){
if ui.item(users[i].name,users[i].email){
draft=users[i]
editing=true
}
}
}
}
}
```

| | tokens | without indentation | against Siqod |
|---|---|---|---|
| Siqod, frame loop | 307 | 307 | 1.0 |
| SwiftUI (`@Observable` store, `NavigationStack`) | 578 | 490 | 1.6 |
| Siqod, Elm architecture (same helpers) | 521 | 521 | 1.7 |
| React (hooks, `fetch`) | 658 | 550 | 1.8 |
| Jetpack Compose (ViewModel, Ktor, no imports) | 669 | 591 | 1.9 |
| Flutter (`http`, `FutureBuilder`) | 812 | 723 | 2.4 |

One text field, the unit forms are made of: frame loop 9 tokens (`ui.input("Name",mut draft.name)`), SwiftUI 10, Compose 17, a tree with `|mut m,s|` closures as handlers 20, React 25, Elm architecture 26 (a variant, an `update` arm, the widget).

Caveats, as in `docs/token-economy.md`: one author, one sample per cell, the API does not exist yet, and the references were written by hand, not by models. The numbers show where the tokens go (state plumbing, not widgets); whether models write the frame loop correctly the first time is measured in 5.6b and again in 6.1 **[measure]**.

### 3.10 Language changes

| Change | Why | Tokens | Risk |
|---|---|---|---|
| `!ui` effect (done, 5.6c1) | A capability like `!net`: a dependency without it cannot open a window or read input; signatures show which functions draw. | None in programs (inferred for private functions and `main`). | None; one more name in the effect table. |
| `with expr{ }` runs `expr.exit()` on leaving (a `Scope` trait in the prelude); `with name=expr{ }` keeps its meaning (done, 5.6c1: the parser writes the block `{ var w = expr; defer w.exit(); { } }`, `E0471` for a value that is no `Scope`) | Containers whose nesting the parser checks. Also what locks, timers and files want. Python's `with`, which models know. | 10 per container against 11 with `end` and 10 with a closure. | Small: the lowering is the existing `defer` around a block. A scope left by a trap does not run `exit`, as `defer` does not. The head takes no struct literal, as `if` does not: containers are calls. |
| Mutable packed buffers `Buf[T]` for every fixed-size number type (copy-on-write like lists, 16 bytes at a time as `U8x16`, usable on wasm without the vectors). Done: 5.6c2 | Framebuffers, atlases, vertex data, PCM audio (5.9), and every binary format the library writes today into `List[Int]`. | Not seen by application code. | Touched the type checker, both value representations and every backend. The largest prerequisite. |
| `comptime embed("path")` (design §9) giving `Bytes` (done, 5.6c3: relative to the source file, in the lock digest) | Fonts, icons and images inside the executable. | 5 per asset. | Small. |
| FFI: C-callable functions, calls through a function pointer, structs by value, `@symbol` aliases, framework `@link` (§8.1) | Every platform's window procedure, class or listener is a callback; COM and JNI are function tables; AppKit and UIKit pass rectangles by value. | Library only. | Calling conventions per target (Win64, System V, AAPCS64 with homogeneous float aggregates, Darwin's variant). |

Not proposed, though they would shorten some programs; each waits for a measured need: `mut` bindings in patterns (`match page{Edit(mut u)=>`), which would let navigation state carry the value being edited; parameter modes in closure types (`|mut T|`, written in design §4 for `Shared[T]`); closures that borrow the variables around them for the length of a call.

### 3.11 What the Elm architecture would keep, and how much of it survives

A program in the frame loop can still be written as model, message and update where that pays (a game's simulation, an undo history): collect `Msg` values from the event branches and apply them after the loop body. The library does not need two models for that. What is lost against D1's alternative is the guarantee, not the possibility.

## 4. Rendering architecture

Own rendering on every target, one pipeline, two layers.

```
program ─► ui: tree of nodes ─► diff ─► layout ─► display list ─► gfx
                 │                                                  │
                 └─► semantic tree ─► accessibility adapters        ▼
                                                  flatten ─► sparse strips (CPU)
                                                                    │
                              ┌─────────────────────────────────────┤
                              ▼                                     ▼
                  CPU compositor ─► pixels            GPU compositor ─► swap chain
            (reference; embedded; fallback)      (D3D11 · Metal · GLES 3 · WebGL2)
```

**`gfx`** (usable without `ui`, for games and drawing): `gfx.Image` (a `Buf` of premultiplied RGBA8), `gfx.Canvas` with paths (lines, quadratic and cubic curves, arcs), fill (non-zero, even-odd) and stroke (width, joins, caps, dashes), solid colors, linear and radial gradients, images (nearest, bilinear), clips, transforms, rounded rectangles and blurred shadows as primitives, text runs (§6), blending in linear light with sRGB surfaces. `gfx.Surface` is a window's or display's drawable.

**The reference renderer is the CPU renderer.** It defines what every picture is; the interpreter, native code on every target and wasm must produce the same bytes from the same display list (integer and fixed-point arithmetic in coverage, no dependence on float rounding modes). Golden images are therefore independent of platform, and what `siq ui shot` shows a model is what every user sees.

**Sparse strips**, after Vello's CPU and hybrid renderers [22]: paths are flattened and turned into strips of coverage per tile row on the CPU (in parallel per tile after 5.1); a compositor turns strips, solid spans, gradients, images and glyphs into pixels. The CPU compositor is the reference and the embedded renderer (it works in bands of a few lines, §8.7). The GPU compositor uploads strips and glyphs into an atlas and draws instanced quads: two pipelines, vertex and fragment shaders only, no compute, so it runs on OpenGL ES 3.0 and WebGL2. Each scrolled region and each animated subtree is a cached layer, so scrolling re-composites without rasterizing.

**Why not GPU path rendering** (tessellation, stencil-and-cover, compute): each is a renderer per API with its own shaders and its own pixels; with strips the per-API code is a swap chain, an atlas texture, two pipelines and a few hundred lines, and the pixels are the reference's to within blending.

**GPU API per platform, for the compositor only** (5.9 owns the general GPU layer for games; the compositor moves onto it when it exists):

| Target | First (5.6h) | GPU compositor (5.6s) | Reason |
|---|---|---|---|
| Windows | CPU, `SetDIBitsToDevice` | Direct3D 11, DXGI flip-model swap chain; HLSL compiled by `D3DCompile` on first run and cached | D3D11 is two pipelines' worth of API; D3D12 gains a compositor nothing. WARP is its software fallback. |
| macOS, iOS | CPU into an `IOSurface` set as `CALayer.contents` | Metal on `CAMetalLayer`; MSL compiled by `newLibraryWithSource:` | The only GPU API there. |
| Android | CPU, `ANativeWindow_lock` / `unlockAndPost` | OpenGL ES 3.0 through EGL | 98.1% of devices against 91.2% with Vulkan [26]. |
| Linux | CPU, `wl_shm` buffers (Wayland) or `MIT-SHM` (X11), both by speaking the protocol; the executable stays static | EGL + GLES through `libwayland-client`/`libEGL` (a dynamic executable) | A GPU surface needs the system's client library [29]. |
| Browser | CPU in wasm, `putImageData` on a 2D canvas | WebGL2 | 97.3% against WebGPU's 88.6% [24][25]. |
| Embedded | CPU in bands to the display driver | none | No GPU. |

## 5. Layout

**One pass of box constraints with the vocabulary of flexbox.** A parent gives each child a minimum and maximum width and height; the child answers with a size; the parent places it ("constraints go down, sizes go up, parent sets position" [48]; Compose measures each child once for the same reason [49]). Containers: `row` and `col` (main axis with `gap`, `grow` and `shrink` shares, `align` across, `justify` along, `wrap`), `stack`, `grid(columns)` (fixed, share or content-sized tracks), `scroll` (unbounded along its axis), `rows` (virtualized: fixed or estimated-then-measured heights). Per node: `w`, `h`, `min`/`max`, `pad`, `grow`, `align`, `aspect`. Units are logical points as `Int` (1 point is 1 pixel at 96 dpi on desktop, 1 dp on Android, 1 pt on Apple systems, 1 CSS pixel in the browser); geometry is `Float` inside and snapped to device pixels when painted. Right-to-left locales mirror `row`, `align` and `pad` start and end.

- **Against a constraint solver** (Auto Layout): constraints that conflict or leave a layout ambiguous are found at run time, logged and broken arbitrarily [50]: a class of error that compiles. Constraints are also the most tokens per relationship.
- **Against CSS flexbox and grid in full** (Yoga, Taffy [51]): content-based minimum sizes, multi-pass shrinking and baseline rules make an engine of thousands of lines whose results surprise even its users; a model needs rules it can run in its head.
- **Why flexbox's words**: `row`, `gap`, `grow`, `align`, `justify`, `wrap` are what models have written most, in CSS, React Native and Compose. The rules behind them are the simpler single-pass ones, and the topic sheet states them exactly (5.6w).
- **Overflow is a diagnostic.** Content that does not fit is clipped, and `siq ui check` reports it with the node and the missing points (U0201), as it reports text cut off (U0202), touch targets under 44 points (U0203) and contrast under 4.5:1 (U0204).

## 6. Text

### 6.1 Stages

| Stage | Contents | Covers | Size (lines of Siqod, estimated from [31][32]) |
|---|---|---|---|
| T0 | Bitmap fonts baked at build time from a TrueType file (1, 2 or 4 bits per pixel), fixed layout left to right | Embedded; the first pixels | 600 |
| T1 | sfnt parser (`cmap` 4 and 12, `glyf` with composites, `loca`, `hmtx`, `head`, `hhea`, `maxp`, `OS/2`, `kern`), outlines to `gfx` paths, a glyph cache and atlas, layout left to right with wrapping at spaces, measuring and hit-testing, a bundled font (Latin, Greek, Cyrillic) | English and European languages, well enough for every example | 3,000 |
| T2 | `GSUB`/`GPOS`/`GDEF` (ligatures, kerning, marks, contextual lookups), UAX #9 bidi, UAX #14 line breaking, UAX #29 graphemes and words (tables generated from the Unicode data at build time), system font files found and used for fallback | Most of the world's simple scripts, Hebrew, mixed-direction text, correct caret movement | 9,000 |
| T-os | Runs T2 cannot shape (a script without a shaper yet, color emoji) are drawn by the platform into a bitmap that enters the atlas: DirectWrite `IDWriteTextLayout` on a bitmap render target; Core Text `CTLineDraw` into a `CGBitmapContext`; Android `Canvas.drawText` on a `Bitmap` through JNI (plain calls, no class of our own) read with `AndroidBitmap_lockPixels`; the browser's `fillText` on an offscreen canvas | Arabic, Indic, Thai, CJK with system fonts, emoji, on every platform but Linux and embedded | 400 per platform |
| T3 | Shapers for Arabic, Indic, Khmer, Myanmar, Thai/Lao, Tibetan, Hangul and the Universal Shaping Engine [30]; CFF and CFF2 outlines; variable fonts (`fvar`, `gvar`, `avar`, `HVAR`); color glyphs (`COLR` v0 and v1; `sbix` and `CBDT` once PNG decoding exists) | The same text everywhere, Linux and embedded included; T-os no longer needed | 30,000 |

About 12,000 lines to the end of T2, about 45,000 to the end of T3: the size of rustybuzz, swash and unicode-bidi together (50,000 lines of Rust). T3 is many sessions and has no deadline in the plan other than its order; T-os is why it can wait.

### 6.2 Decisions inside the text stack

- **The default font is the bundled one on every platform**, so that the same text has the same width everywhere. A program may ask for the system's interface font (`ui.font_system()`); Apple's is a variable font and needs T3.
- **System fonts are read as files**, not through a text API: Windows from the registry key `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts` and `%WINDIR%\Fonts`; macOS and iOS through `CTFontCreateForString` and the descriptor's URL; Linux by scanning `/usr/share/fonts`, `/usr/local/share/fonts` and `~/.local/share/fonts` once into an index in `~/.cache`; Android through `ASystemFontIterator` and `AFontMatcher_match` (API 29; `/system/etc/fonts.xml` before) [36]. The browser gives no files: the bundled font is embedded, further fonts are fetched, and T-os covers the rest.
- **No hinting and no subpixel (LCD) antialiasing.** Grayscale coverage with vertical positions snapped to the pixel grid. Both are left out for good: they are large, patent- and platform-specific, and matter least on the dense displays that are now the majority.
- **Text input** is own code on top of T1/T2 (caret, selection, word movement by UAX #29, clipboard, undo) with the platform's input method bridged in (§8). Selection of text outside inputs comes after input works (5.6p).

## 7. Accessibility

**The semantic tree is the interface's primary form, not an export of it.** Every node has a role, a name, a value, a state and actions because the widget calls require them: `ui.button(label)` cannot be written without a name; `ui.image(src,alt)` takes its description as a parameter (`""` marks decoration, by intent); `ui.input(label,mut s)` has its label. A custom widget drawn on a `ui.canvas` declares `ui.role(...)` or is reported by `siq ui check` (U0301). The same tree is what tests query, what `siq ui dump` prints and what a model reads (§9): an interface a test can drive is one a screen reader can.

Following AccessKit [45]: `ui` holds the tree with stable ids (§3.4) and gives each platform adapter the full tree once, then the nodes that changed after each frame, and receives actions (activate, focus, set value, scroll, increment) that arrive in the next pass as the events the widget would have got from a pointer. Adapters, all in Siqod:

| Platform | API | What it takes |
|---|---|---|
| Windows | UI Automation: answer `WM_GETOBJECT` with `UiaReturnRawElementProvider`; COM objects implementing `IRawElementProviderSimple`, `IRawElementProviderFragment`, `IRawElementProviderFragmentRoot`, and the patterns `IInvokeProvider`, `IToggleProvider`, `IValueProvider`, `IRangeValueProvider`, `ISelectionItemProvider`, `IScrollProvider`, `ITextProvider`; `UiaRaiseAutomationEvent` | COM objects written in Siqod: vtables of C-callable functions (§8.1) |
| macOS | A class made at run time from `NSAccessibilityElement` per node (`accessibilityRole`, `accessibilityLabel`, `accessibilityValue`, `accessibilityFrame`, `accessibilityChildren`, `accessibilityPerformPress`), `NSAccessibilityPostNotification` | The Objective-C runtime (§8.1) |
| iOS | `UIAccessibilityElement` objects in the view's `accessibilityElements`, a subclass for `accessibilityActivate`, `UIAccessibilityPostNotification` | The same |
| Linux | AT-SPI2: the bus address from `org.a11y.Bus.GetAddress`, objects exporting `org.a11y.atspi.Accessible`, `Component`, `Action`, `Value`, `Text`, `EditableText`, events as signals | A D-Bus client in Siqod over a Unix socket (about 1,500 lines; no library) |
| Android | `AccessibilityNodeProvider` behind the view: `createAccessibilityNodeInfo(int)`, `performAction(int,int,Bundle)`; `sendAccessibilityEvent` | A Java subclass: the dex of D5 (§8.4) |
| Browser | A DOM subtree of elements with ARIA roles and states positioned over the canvas, always present; focus and clicks on them become actions | 5.5's host |
| Embedded | none | |

Also from the tree: keyboard focus order and focus rings, activation by Enter and Space, the system's text-size setting scaling type, high-contrast themes, reduced motion.

## 8. Platform backends

### 8.1 What the FFI must learn (5.6c)

| Need | For | Today |
|---|---|---|
| F1 Functions C can call, with their address as a `Ptr` (`@export(c)`) | `WNDPROC`; Objective-C method implementations (`class_addMethod`); `ANativeActivity` callbacks; JNI `RegisterNatives`; COM vtables of our own objects; `CADisplayLink`/`AChoreographer` callbacks | The attribute is known, nothing is generated |
| F2 A call through a function pointer with a declared prototype | COM methods (`(*obj)->lpVtbl->Method`), JNI (`(*env)->FindClass`), `IMP`s | Missing |
| F3 `@layout(c)` structs by value as arguments and results, per ABI: Win64 (by hidden pointer above 8 bytes), System V x86-64 (classification, `MEMORY` returns), AAPCS64 (homogeneous float aggregates of up to four in `v0`-`v3`, up to 16 bytes in `x0`/`x1`, larger through `x8`) | `CGRect`, `CGPoint`, `CGSize`, `NSRange`, `UIEdgeInsets`; a few Win32 and COM calls | Only by pointer |
| F4 One symbol under several prototypes (`@symbol("objc_msgSend")` on an `extern` function) | `objc_msgSend` "must be cast to an appropriate function pointer type" per call [43]; `objc_msgSend_stret` on `macos-x64` only | Missing |
| F5 Frameworks and system libraries as `@link` targets on Apple systems (`@link("AppKit.framework")`), bionic's graphics libraries on Android (`libEGL.so`, `libGLESv3.so`, `libjnigraphics.so`, already allowed) | AppKit, UIKit, QuartzCore, Metal, CoreText, CoreGraphics, IOSurface | `/usr/lib/libNAME.dylib` only |
| F6 UTF-16 text across the boundary (`Str.to_utf16`, `Str.from_utf16`) | Win32 `W` functions, JNI strings, `NSString` | Inside the runtime only |
| F7 On wasm: imports and exports declared in Siqod and a `Buf` the host can see | The browser host (5.5) | `E0218` |
| F8 A thread that stays the system's UI thread, with the program's `main` either stepped on it or on its own thread (5.1a) | AppKit, UIKit, Android views | One thread |

The Objective-C runtime is a C API (`objc_getClass`, `sel_registerName`, `objc_msgSend`, `objc_allocateClassPair`, `class_addMethod`, `class_addProtocol`, `objc_registerClassPair`), so AppKit and UIKit need no Objective-C compiler: classes are made at run time with Siqod functions as methods. Blocks, where an API insists on one, are `@layout(c)` structs with `_NSConcreteGlobalBlock` as `isa` and an exported function as `invoke`.

### 8.2 The event loop and the scheduler

The scheduler gets a **guest mode** (5.6c): `task.sys_drive()` runs ready tasks until none is ready and returns the next timer deadline and the descriptors waited on; `task.sys_wake()` may be called from any thread. The platform's loop is the host everywhere:

| Platform | Loop | Waits and wakes |
|---|---|---|
| Windows | Ours: `MsgWaitForMultipleObjectsEx` then `PeekMessageW`/`DispatchMessageW` | Socket events as handles (`WSAEventSelect`), the next deadline as the timeout; a wake is an event object. During a move or resize `DefWindowProcW` runs its own loop [52], so `WM_TIMER` and `WM_PAINT` inside it call `sys_drive` and paint. |
| macOS | Ours: `nextEventMatchingMask:untilDate:inMode:dequeue:` and `sendEvent:` | Sockets through a `CFFileDescriptor` source on the run loop, the deadline as `untilDate`; a wake is an application-defined `NSEvent`. Live resize runs AppKit's tracking loop: drive and paint from `windowDidResize:`/`displayLayer:`. |
| Linux | Ours: the scheduler's own `poll`, with the display's descriptor added | Nothing new. |
| Android | The system's: callbacks on the main thread's `ALooper` | `AInputQueue_attachLooper`, `ALooper_addFd` for sockets and a wake pipe, `AChoreographer_postFrameCallback64` (API 29; `postFrameCallback` before) for frames [37]. `main` runs as a stepped task first, on its own thread after 5.1a (5.2d): a long computation must not hold the UI thread past the 5 s of an ANR. |
| iOS | The system's: `UIApplicationMain` never returns | A `CFRunLoop` observer and sources drive the scheduler; `CADisplayLink` for frames. `main` is started as a task from `application:didFinishLaunchingWithOptions:`. |
| Browser | The browser's: wasm cannot block the main thread [53] | The module exports `step`; the host calls it from event listeners, `requestAnimationFrame`, timers and resolved promises. |
| Embedded | Ours: a loop that sleeps until an interrupt | Input and tick interrupts set a flag; `sys_drive` runs between them. |

Because tasks are state machines, `while ui.frame(){ ... }` is the same program under all seven: where the system owns the loop, the program is suspended inside `ui.frame()` between callbacks.

One UI thread. After 5.1c, `ui.load` tasks and strip generation run on the pool; the tree, layout and the platform calls stay on the UI thread. `!ui` calls outside a frame (from a spawned task) trap with a message.

### 8.3 Windows

`user32` (`RegisterClassExW`, `CreateWindowExW`, the message loop), `gdi32` (first pixels), `dxgi`/`d3d11`/`d3dcompiler_47` (compositor), `imm32`, `uiautomationcore`, `dwmapi`, `shcore`.
- **State (5.6h1, first stage, 2026-11-20):** `std.window` (`compiler/std/window.sq`, topic `window`) has the window class and procedure, the message loop (`PeekMessageW`, polled once a frame: no `MsgWaitForMultipleObjectsEx` yet), a surface in a DIB section stretched to the client area (`StretchBlt`, nearest neighbour, black bars), per-monitor v2 DPI and `WM_DPICHANGED`, mouse (`WM_MOUSE*`, not `WM_POINTER*`), keys with scan codes mapped to the browser's `code` names, `WM_CHAR` with surrogates, wheel, fullscreen, cursor visibility, title, `DwmFlush` pacing with a timer fallback, and read-back by `WM_PRINTCLIENT` or `PrintWindow`. The API is OS-neutral in shape (the accessors of `std.web`) so the other systems' backends slot behind it. Not yet: pointer messages for touch and pen, the clipboard, IME, painting inside the move and resize loop, `MsgWaitForMultipleObjectsEx` with the scheduler's waker, several windows.
- DPI: `SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)`, `GetDpiForWindow`, `WM_DPICHANGED` with its suggested rectangle.
- Dark mode: `AppsUseLightTheme` under `HKCU\...\Themes\Personalize`, `WM_SETTINGCHANGE` with `ImmersiveColorSet`, the title bar by `DwmSetWindowAttribute(DWMWA_USE_IMMERSIVE_DARK_MODE = 20)` [54].
- Input: `WM_POINTER*` (mouse, touch and pen in one), `WM_KEYDOWN`/`WM_CHAR` with surrogates, `WM_MOUSEWHEEL`/`WM_MOUSEHWHEEL`. Input method: IMM32 first (`WM_IME_STARTCOMPOSITION`, `WM_IME_COMPOSITION` with `GCS_COMPSTR`/`GCS_RESULTSTR` read by `ImmGetCompositionStringW`, `ImmSetCompositionWindow` and `ImmSetCandidateWindow` at the caret); the Text Services Framework (`ITextStoreACP`) only if a measured need appears (reconversion, some dictation).
- Clipboard: `OpenClipboard`, `CF_UNICODETEXT`, `CF_DIBV5`. Cursor: `SetCursor`. Icon: an `RT_GROUP_ICON` resource (the PE writer gets a `.rsrc` section).

### 8.4 Android

Without bytecode (5.6h): `ANativeActivity` callbacks (`onNativeWindowCreated`, `onInputQueueCreated`, `onPause`, `onResume`, `onSaveInstanceState`, `onConfigurationChanged`, `onContentRectChanged`, `onLowMemory`), `ANativeWindow` for pixels, `AInputQueue` for touch and keys (`AMotionEvent_*`, `AKeyEvent_*`), `AConfiguration` for density and night mode, JNI calls on framework objects for what the NDK lacks (insets from `getRootWindowInsets`, the clipboard, `KeyEvent.getUnicodeChar`).

**What cannot be done without Java**, precisely:
- *Composing text.* An input method talks to the `InputConnection` a focused `View` returns from `onCreateInputConnection`, an override. `ANativeActivity_showSoftInput` only shows the keyboard [37]; text then arrives as key events, which carry no composition, no CJK, no autocorrect and no swipe typing. Google's own answer for native games is a Java class shipped beside the C code [38].
- *Screen readers.* `AccessibilityNodeProvider` is an abstract Java class returned from `View.getAccessibilityNodeProvider()`; the NDK has no accessibility API [39].
- *The back gesture on target SDK 36.* `KEYCODE_BACK` is no longer delivered; an `OnBackInvokedCallback` (a Java interface) must be registered [41].
- *Results of other activities and permission dialogs* (`onActivityResult`, `onRequestPermissionsResult`): overrides.

**The solution (D5): a dex written by `siq`.** `dex.sq` writes a `classes.dex` from a table: header with its Adler-32 and SHA-1, the sorted id sections, class definitions, code items and the map list [42]. Its classes are fixed for all apps and contain no logic: `SiqActivity extends NativeActivity` (installs the view, registers the back callback, forwards results), `SiqView extends View` (`onCreateInputConnection`, `onCheckIsTextEditor`, `getAccessibilityNodeProvider`, `dispatchHoverEvent`), `SiqInput extends BaseInputConnection` (`commitText`, `setComposingText`, `finishComposingText`, `setComposingRegion`, `deleteSurroundingText`, `getTextBeforeCursor`, `getTextAfterCursor`, `getSelectedText`, `setSelection`, `performEditorAction`), `SiqA11y extends AccessibilityNodeProvider`, `SiqBack implements OnBackInvokedCallback`. Every method body loads its arguments and calls a `native` method; the natives are Siqod functions bound with `RegisterNatives` (F1, F2). About 15 classes and 60 methods of a dozen instructions each; the writer is about 2,000 lines. The manifest then names `SiqActivity` and sets `hasCode`.

Store: Google Play takes new apps only as an Android App Bundle [40]: a zip with the manifest and resources as protocol buffers and JAR signing; `siq` gets a writer for it beside the APK's (5.6t). Target API 36 is required from 2026-08-31 and 16 KiB pages (already done) [40]. Apps targeting API 35 draw edge to edge, so insets become safe-area padding in `ui` [41].

### 8.5 macOS and iOS

macOS: `NSApplication`, an `NSWindow`, a content `NSView` subclass made at run time (`acceptsFirstResponder`, `mouseDown:` and its family, `scrollWheel:`, `keyDown:` passed to `interpretKeyEvents:`, `viewDidChangeBackingProperties`, `viewDidChangeEffectiveAppearance`), layer-backed with an `IOSurface` or a `CAMetalLayer`; frames from `CADisplayLink` (`-[NSView displayLink:target:selector:]`, macOS 14) or `CVDisplayLink` before; a minimal `NSMenu` (Quit, Edit with the standard selectors so that shortcuts work). Scale from `backingScaleFactor`, dark mode from `effectiveAppearance`. Input method: the view adopts `NSTextInputClient` (`insertText:replacementRange:`, `setMarkedText:selectedRange:replacementRange:`, `unmarkText`, `selectedRange`, `markedRange`, `hasMarkedText`, `attributedSubstringForProposedRange:actualRange:`, `validAttributesForMarkedText`, `firstRectForCharacterRange:actualRange:`, `characterIndexForPoint:`, `doCommandBySelector:`). Clipboard: `NSPasteboard`. Bundle: `Info.plist`, an `.icns` written by `siq`.

iOS (needs 5.3): `UIApplicationMain` with a delegate class made before the call; a `UIWindow`, a `UIViewController`, a `UIView` whose `layerClass` is `CAMetalLayer`; `touchesBegan:withEvent:` and its family; `safeAreaInsets`; `traitCollection` for dark mode and text size; the keyboard's frame from `UIKeyboardWillChangeFrameNotification`. Text: `UIKeyInput` gives only `insertText:` and `deleteBackward`; marked text, which CJK input needs, takes `UITextInput` with its position and range classes and a tokenizer (about 30 methods) [43]. Clipboard: `UIPasteboard`.

### 8.6 The browser

Needs 5.5's host. Imports: a canvas (`getContext("2d")`, `putImageData`; later WebGL2 calls), `requestAnimationFrame`, pointer, wheel, key, `compositionstart`/`update`/`end` and `beforeinput` events, `ResizeObserver` with `devicePixelContentBoxSize`, `matchMedia("(prefers-color-scheme: dark)")`, `env(safe-area-inset-*)` read from a probe element, the asynchronous clipboard, `history`, `fetch` behind `std.http`, `localStorage` behind `ui.persist`.
- Input: a `<textarea>` kept under the caret takes focus when an input is focused, so that the browser's input methods, mobile keyboards and autofill work; `EditContext` is the better API but is in Chromium only [55].
- Accessibility: §7. Always on, unlike Flutter's [16].
- Tests in a real browser (5.5e6): `compiler/tests/cdp.mjs` drives a headless Chromium-family browser through the debugging protocol (real clicks and keys, the accessibility tree, screenshots, waiting for a condition instead of a slow answer); the page and the module call each other through `window.siq.call` and `window.siqImports`, and `std.web_http` is `std.http` over `fetch` for a task.
- Left out with D4: selection of text outside inputs, find-in-page, indexing, the browser's translation.

### 8.7 Linux

Wayland by speaking the protocol over its Unix socket (32-bit words, descriptors as ancillary data [56]), which needs `sendmsg`/`recvmsg` with `SCM_RIGHTS` and `memfd_create` in the runtime: `wl_compositor`, `wl_shm`, `xdg_wm_base`/`xdg_toplevel`, `wl_seat` (pointer, keyboard, touch), `wl_data_device` (clipboard), `wp_fractional_scale_v1` with `wp_viewporter`, `zwp_text_input_v3` (`preedit_string`, `commit_string`, `set_cursor_rectangle`), `xdg_activation_v1`, `zxdg_decoration_manager_v1` where offered. GNOME offers no server-side decoration, so the title bar, borders and resize edges are drawn by `ui`. The keyboard arrives as an XKB keymap in a file descriptor: a reader for the compiled keymap text (keycodes, types, symbols, modifiers) and the Compose table is about 2,500 lines, a known cost of having no `libxkbcommon`. Dark mode from `org.freedesktop.portal.Settings` (`color-scheme`) over the D-Bus client that accessibility needs anyway.

X11 as the fallback, also by protocol: core requests, `MIT-SHM`, XInput2 for touch and smooth scrolling, `XKB` for the map, `_NET_WM_*` hints, selections for the clipboard; input methods through IBus's D-Bus interface. Wayland first.

### 8.8 Embedded

Needs 5.4b/5.4c and `alloc`. The program supplies a display as a value implementing `ui.Display` (`size`, `format`: RGB565, RGB888 or 1-bit; `flush(x,y,w,h,pixels:Buf[U16])`) and feeds input (`ui.touch(x,y,down)`, `ui.key(k,down)`, `ui.turn(steps)` for an encoder). The renderer paints only damaged regions, in bands of a configurable number of lines (default 16: 10 KB at 320 pixels wide), from the same strips. Fonts are T0. No GPU, no accessibility, no input method. Below about 32 KB of RAM the retained tree does not fit; such devices use `gfx` drawing directly (a `Canvas` over a band), without `ui`.

## 9. Testing and tooling for the author

The author is a model: it cannot look at a window. Everything below runs without one.

**Headless sessions.** `ui.test(w,h)` opens a session with no window; input is queued by accessible name and `ui.frame()` returns `false` when the queue is empty and nothing is pending.

```siqod
test"saving needs a name"{
var m=Model.default()
ui.test(390,844)
ui.type("Name","")
ui.tap("Save")
while ui.frame(){edit(mut m)}
assert not m.saving
assert ui.find("Save").unwrap().disabled
ui.golden("edit_empty")
}
```

- **Queries**: `ui.find(name)`, `ui.all(role)`, `ui.has(text)` over the semantic tree. A widget a test cannot find by name is one a screen reader cannot announce.
- **Simulated input**: `ui.tap`, `ui.type`, `ui.key`, `ui.scroll`, `ui.drag`, `ui.resize`, `ui.theme_dark(b)`, `ui.clock(ms)` (animation time is the session's, so tests are deterministic).
- **Golden files**: `ui.golden(name)` compares the semantic dump (`tests/ui/NAME.txt`) and the reference renderer's image (`NAME.png`) byte for byte; `siq test --update-golden` rewrites them. The same files are valid on every host and target (§4), so the comparison also tests each backend's compiler.
- **Network and files in tests** use design §6's `with net = net.fake(routes){ }`, `with fs = fs.memory(){ }` and `with time = time.fixed(ms){ }` (5.6c7): a screen that fetches is tested headless against routes that answer, without `!net` in the test.
- **Per platform**, the real backends are tested where they run: Windows and macOS on CI runners with a desktop session; Linux under `weston --backend=headless` and `Xvfb`; Android on the emulator of 5.2 (`adb shell input`, `screencap`, `uiautomator dump` for the accessibility tree); iOS in the simulator (`simctl io screenshot`); the browser in headless Chromium over its debugging protocol (`Page.captureScreenshot`, `Accessibility.getFullAXTree`, `Input.dispatch*`); embedded under qemu with the flushed bands collected into an image. Each backend's test is the same four example apps driven by the same script, compared with the reference's goldens (exactly for CPU presentation, within 1/255 per channel for GPU compositors).

**The loop a model works in** (`siq ui`, and the same over `siq mcp`, 6.2c):

| Command | Gives |
|---|---|
| `siq ui dump app.sq [--size 390x844] [--script s.txt]` | The semantic tree as indented text: role, name, value, state, bounds. A screen of 50 nodes is about 400 tokens. |
| `siq ui shot app.sq -o out.png [--dark] [--scale 2]` | The reference renderer's image, for models that read images. |
| `siq ui check app.sq` | The findings of `std.ui_lint` (5.6f10), one line each with code, node ref, rule and fix: U0301 to U0303 accessibility (`Ui.audit`), U0305 and U0306 (a name that contradicts the text, a node an agent would trust that a person cannot see: R50-2), U0307 (a confirmation surface that is translucent), U0401 to U0412 for the rules D1 to D12 (clipped or cut text U0405, target size U0407, occlusion U0410, contrast U0406, reflow at 320 U0412, ...) and U0421 to U0432 for M1 to M12; U0305, U0306, U0402, U0405, U0406, U0407, U0410, U0411 and U0307 are errors and exit 1. The U01xx model rules (a body that is not idempotent, duplicate identities, unkeyed reordering) are not built. |
| `siq ui run app.sq --script s.txt --trace` | A scripted run printing each event, the state's `Show` after it and the tree's changes. |
| `siq ui dev app.sq` | A window that rebuilds on save and restarts with the state `ui.persist` kept. |
| `siq ui bench app.sq` | Times per pass and per stage against the budgets of §10. |

Script lines are the test functions' names: `tap Save`, `type Name Ada`, `key Enter`, `wait 300`, `size 800x600`, `dump`, `shot a.png`.

**No hot code replacement.** Code is machine code without a runtime; replacing it in a running process is out. The substitute is speed: an incremental dev build (design §14: under a second) and state restored from `ui.persist`.

## 10. Budgets **[measure]**

Measured by `siq ui bench` on the four example apps and recorded in `docs/performance.md`; a regression past a budget fails CI. Reference machines: the development desktop, the Android emulator of 5.2 until a phone is at hand (5.10), qemu for embedded (sizes only; times need a board).

| | Budget | Compare |
|---|---|---|
| Frame, desktop and phone | 16.6 ms at 60 Hz, 8.3 ms at 120 Hz, for a screen of 1,000 nodes | |
| of which: one pass of the body | 0.3 ms (two per input event) | egui: 1 to 2 ms for a whole frame [1] |
| diff, layout, semantic update | 1.0 ms | |
| strips for 10% of a 1080p surface changed | 3 ms on one core | |
| composite and present | 2 ms (GPU), 4 ms (CPU, damage only) | |
| Idle | No frames and no CPU without a wake | |
| Scrolling a list of 100,000 rows | Inside the frame budget: only visible rows are built | |
| Input to presented frame | One frame | |
| Memory: retained node | 128 bytes plus its text | |
| Memory: counter app, heap without surfaces and font | 1 MB | |
| Glyph and strip atlas | 4 MB cap by default, evicted by age | |
| Embedded, 320 by 240, 50 nodes | 48 KB RAM with the band buffer; 120 KB flash with two baked font sizes | LVGL recommends a 48 kB heap and 180 kB flash [46]; Slint under 300 KiB RAM [15] |
| Executable: counter, desktop | 600 KB with a 150 KB font subset | tiny-skia alone is 200 KiB [23]; design §14: hello world under 100 KB |
| wasm: counter | 400 KB plus the font, 250 KB compressed | |
| APK: counter, one ABI | 1 MB | Flutter: "a few megabytes compressed" [57] |
| Start to first presented frame | 50 ms desktop; 150 ms after activity creation on Android | |

## 11. Risks

1. **The model is unproven with models.** The frame loop wins on tokens by construction; first-try correctness is a hypothesis until 5.6b. If the Elm architecture wins there, §4 to §10 stand unchanged and only the `ui` front (5.6f, 5.6j) differs.
2. **The idempotence rule** (§3.2) is the model's one unchecked rule. Mitigation: U0101 in `siq ui check` and in every headless test run.
3. **Text is half the project by size** (§6.1) and T3's shapers are tedious to get right; rustybuzz needed HarfBuzz's 2,252 tests to get there [31]. Those tests are the plan's acceptance suite for T3.
4. **The FFI growth** (§8.1) touches calling conventions on five ABIs; a wrong struct classification is a silent corruption. Mitigation: a table-driven test that calls a C-ABI probe written in Siqod's own `asm`/`@export` on each target.
5. **CPU rendering speed** depends on `Buf`, SIMD stores (V.1b) and threads (5.1): without them a 4K surface will not make 60 Hz on the CPU path. The GPU compositor (5.6s) is the answer for scrolling; damage tracking for everything else.
6. **Input methods** cannot be fully tested automatically; each platform's bridge is tested at the callback boundary with recorded sequences and once by hand with a real input method (Japanese, Chinese pinyin, Korean), recorded in the Log.
7. **Linux without libraries** means owning an XKB keymap reader, client-side decorations, a D-Bus client and two display protocols. Each is bounded, together they are several sessions for a small share of users. Wayland first; X11 may slip.
8. **Android's dex and App Bundle writers** follow public formats [40][42], but Play's processing of a hand-written bundle is verified only by uploading one.
9. **Order with other tasks**: 5.6h's Android and iOS items wait for 5.2d and 5.3; embedded for 5.4; the browser for 5.5; threads change the scheduler under the event loop (5.1c). The plan is ordered so that everything up to the first desktop window needs none of them.

## 12. Left out

| Left out | Reason |
|---|---|
| Native widgets and native look | D6, §2.3 |
| A layout solver, CSS, HTML | §5 |
| Hot code replacement, a visual designer | §9; the author is a model |
| Hinting, LCD antialiasing | §6.2 |
| Rich-text editing (mixed styles in one editable text), text selection across widgets | After 5.6p, when measured need appears |
| Web views, video, maps, camera, sensors, notifications, in-app purchase | Platform modules of their own, later; none is drawing |
| Printing, drag and drop between applications, system tray, native menu bars beyond the minimal macOS menu | Later |
| Several windows on mobile, foldable postures, picture-in-picture | Later |
| Wide color and HDR | sRGB only |
| 3D | 5.9 |
| Indexable, selectable web pages from `ui` | D4; use `web` |
| `ui` under 32 KB of RAM | §8.8; use `gfx` |

### 12.1 Where the vision cannot be met as stated

1. **"No Java" on Android** holds for the pipeline, not for the product: text input, screen readers and the back gesture exist only behind Java classes [38][39][41]. `siq` can write the bytecode itself (D5); it cannot avoid it.
2. **The App Store requires Apple's tools.** Uploads must be built with Xcode 26 and the iOS 26 SDK since 2026-04-28 [58]; icons must be in an asset catalog (`Assets.car`, error ITMS-90713), whose format Apple does not document and only `actool` writes [59]; notarization goes through `notarytool` [58]. `siq` can write the Mach-O, the bundle, the signature, the privacy manifest and the launch-screen key; a hand-written asset catalog rests on reverse engineering, and stamping the Xcode and SDK versions into `Info.plist` without having used them is a statement to Apple the user must decide to make. Running on the simulator and on the user's own devices is unaffected. `[?]` for 5.3.
3. **Shaders are foreign languages.** The compositor's shaders are strings of HLSL, MSL, GLSL ES and WGSL compiled by the system at run time [27][28]; no toolchain is in the pipeline, but the text is not Siqod. A shader subset of Siqod compiled to each of them and to SPIR-V belongs to 5.9.
4. **The browser needs JavaScript**: wasm reaches no DOM, canvas or event without it. The host is a small script `siq` writes (5.5).
5. **A bundled font is foreign data**, and until T3 complex scripts on Linux and embedded are not shaped.
6. **A GPU surface on Linux needs the system's client libraries** [29]; the executable is then dynamic. The CPU path stays static.
7. **"Kilobytes of RAM"**: `ui` needs an allocator and about 32 to 48 KB; below that, `gfx` only.

## 13. Addendum: the first slice, the look and the rules (2026-12-18)

What was built (5.6f5): seven library modules, `ui_theme` (tokens, three themes, contrast checks), `ui_node` (nodes, events, actions, ids, hit test, text rules), `ui_layout`, `ui_field` (editing model), `ui` (frame, actions, focus, snapshots, damage, dump, audit), `ui_widgets` (22 widgets) and `ui_paint` (render and repaint at 1x and 2x); tests and the gallery in `compiler/tests/ui`.

**D1 and D2 as built.** `ui.frame()` needs a context behind it that no program-wide cell gives yet (5.6b3a1), so a frame is `u.begin()` ... `u.finish()` on a `Ui` handle (a `Shared` context: a copy is the same session). That handle is also what makes `with u.col(){ }` work: the scope value carries it and its `exit` closes the container. Widgets are `!ui` (`@performs(ui)`). The program owns the loop; a platform backend (5.6h) will call `begin`, the program's body and `finish`.

**Nodes are plain numbers.** The tree is a flat list of structs of `Int` only (parent, first child, next and previous sibling by index) and the texts live in a table of the frame. Measured: a struct with a text field is copied on every field store (two allocations per store), an all-number struct is stored in place; moving the texts out halved the allocations of a frame (first version 16 MB per steady frame, now 8 MB for 1000 nodes). `Ui.find` and `Ui.all` give a `View` with the texts.

**The look**, decided and then corrected after looking at the pictures (`compiler/tests/ui/gallery`): one neutral surface ramp, one ink ramp, one blue accent, success, warning, error (colours revised once by the audit of research reports R44 and R45, "tokens v1": 16 role values moved so that muted text, accent text and filled-button labels also reach the perceptual bars, and the pair list gained the control border on pressed, sunken and soft fills, which had been 2.91:1); text 4.5:1 and the borders and marks of controls 3:1 in every theme, checked by `Theme.checks()` for each state (normal, hover, pressed, selected, disabled, invalid); a disabled control is flat (no border, no accent) with muted text that still reaches 4.5:1; controls 40 px (48 for touch), buttons, fields and menus radius 8, cards and dialogs 16, check boxes 4, switches and bars round (a radius of 16 is cut to half the height); borders on whole pixels, the focus ring 2 px two pixels outside the control (inside for rows, tabs and cells), one soft shadow under overlays only, no gradient, no animation. Changed after looking: the first gallery showed columns shrunk to their content (containers now fill the cross axis), grid cells stretched to the tallest cell (now natural height), menu rows cut to "R..." (rows fill the menu), a double border on a focused field (accent border plus ring: the border now stays and the ring says focus), and a black outline on yellow buttons in high contrast (the border is white). Type is Inter (5.6f10, layer 4): Regular for text and SemiBold for titles, headings, button labels and badges; hierarchy is size, weight and colour.

**Rules of the research report R42 (`docs/deepsearch/analiz-R42.md`, section 3).** Adopted and tested: R1 one hit test for pointer and tree (`Obscured`), R2 one action path (a click is a hit test and an action; a differential test compares dumps and pictures), R3 the frame takes events and `advance(ms)` only (no clock, random or map order inside), R4 `Ui.audit` (U0301, U0302, U0303), R5 names capped at 256 bytes, values at 4096, hidden characters escaped in the dump, R6 disabled and hidden nodes are unreachable, R7 ids carry a 16-bit surface prefix, R8 origins lower only and inherit the lowest (`untrusted()`; `Trusted` only from `Ui.surface`), R9 the destructive hint is documented as a hint, R10 damage as merged integer rectangles with `repaint == render` over random scripts, R14 every focusable node once in tree order, R16 snapshot ids and `Stale`, R17 alert dialogs start on the safe choice and Enter does not delete, R20 states in the tree in the same frame, R21 no animation at all yet, R24 events carry an origin. Done in 9.759 and 9.760: R13 canvas nodes (`Ui.canvas`, `Ui.cells`: a node of role `canvas` with a name, a text alternative and declared marks, pointer, key and text as actions through the one table, damage that keeps `repaint` equal to `render`; the lint reports a canvas with no alternative as U0304) and the multi-line text field (`Ui.area`). Postponed: R11 zero allocation (needs flat lists and tuples in the language: 8 MB and 49 000 allocations per steady frame of 1000 nodes, `docs/performance.md`), R12 CI regression gate (the table is recorded, the gate is not), R15 `siq ui dump --agent` command (the text form `Ui.dump_agent` exists), R18 colour independence beyond the checks (marks and text carry every state already), R19 hover-only affordances (no tooltip exists), R22 golden headers, R23 surfaces with a stride, R25 `siq ui verify`.

**Text (research report R44, decision D3).** Already as the report advises: unhinted outlines, grayscale coverage, a quarter-pixel horizontal position and a whole-pixel baseline, a cache of glyph strips per font, size and position, kerning. Not adopted here: linear-light coverage with stem darkening (a theme option for a later task), shaping cache and page eviction (no shaper yet), grapheme fallback. The bundled font stays Noto Sans for `gfx.Font.default()` (the 59 gfx goldens do not move). Inter, Noto, IBM Plex, Source Sans 3 and JetBrains Mono (OFL) are in `docs/kituplar/fonts`; Inter's digits are proportional and its capital I and lower l need GSUB features (`tnum`, `ss02`) that the engine does not have, so the UI font is an Inter Regular and SemiBold baked with tabular digits and a serifed I and tailed l by `compiler/fonts/subset_ui.py` into the module `ui_font` (5.6f10, layer 4: 62 KB of font each, 167 KB of source, linked only by programs that use `std.ui`). The official Unicode conformance files run in CI as compacted copies (5.6f10, layer 3): LineBreakTest passes in full after one fix (the rule for a word-initial hyphen was applied to Hebrew letters too), BidiCharacterTest passes (a sample in CI, all 91,707 tests when the archive is at hand), and the word and grapheme tests differ only where our tables (17.0) and the files (16.0 or 18.0) are other Unicode versions (6.6c5, 9.160). Next stage: the shaper and Indic and Arabic, in 5.6n.

**The agent port, library side (research report R50, `docs/deepsearch/analiz-R50.md`; items 9.767 and 9.768).** What the library gives a model that drives a window through the tree, in the report's own numbers; the display server's side (the trusted strip, the confirmation card, the log, the kill epoch) is not here. The agent is untrusted and can be steered by what the screen says.

- **R50-1 The node handle.** A node has a generation `gen` (`Node.gen`) and, on demand, a semantic hash. `gen` is the tree's epoch plus one at the node's birth and grows by one in every frame in which the node's role, accessible name, shown text, state bits (not the pointer's `HOVER` and `PRESSED`, not `FOCUSED` and the focus ring: those are the tree's `focus`), allowed actions, effect class, opacity or surroundings (its parent's id, kind and name, the nearest dialog) changed; it is never below the epoch of the birth, so a node that goes and comes back does not repeat an old generation. The hash is the first 128 bits (32 hex digits) of the SHA-256 of `siq-ui-node-v1|` and the role, shown text, accessible name, the mask of the allowed actions (`ui_node.allowed_mask`, one bit per action) and the effect class, each with its length: the same bytes on every target. SHA-256 (a private 3 KB implementation in `ui_node`, tested against `std.crypto`, so that a window does not link the crypto module) and not the toolkit's own 64-bit FNV, because the program that makes the tree is the adversary: a label can be chosen to collide in FNV, not in SHA-256. The FNV fingerprint (`Node.fp`) only counts changes; the hash is what a handle is checked against, computed on demand and kept per node until its fingerprint changes. The handle is `ui_node.Handle{id,epoch,gen,hash,sub}` (`Ui.handle`): the report's five parts, with `sub` (a hash of the subtree, geometry included) in place of the view, a `Ui` being one. `Ui.act_h` and `act_at_h` refuse `Stale` when the node is gone or its `gen` or hash differ, for every action, whatever the epoch; `Ui.act_strict` also refuses when `sub` differs: the hook for the actions the confirmation will class R2 to R4 (the report's rule: R0 and R1 tolerate an epoch that moved, R2 to R4 do not). The tolerance by class is not built. The effect class (`ui_node.effect_class`: 0 nothing to act on, 1 operates, 2 destroys, 3 takes text for a secret) is what the toolkit knows of a node alone, not the risk class R0 to R4, which will come from the effects of the handler (`!net` send is R4). Because an id comes from the parent, kind, name and order, a hostile widget that keeps the name and changes what it shows or does keeps the id; the hash is what tells. `Ui.act` with a snapshot is unchanged; a tree action that claims `HARDWARE` is `AGENT`. `Untrusted` refuses an agent's action on a flagged node.
- **R50-2 Visible text and accessible name.** The two are separate in the node (`text`, `name`), in `View` (`visible_text()`, `accessible_name()`) and in the agent dump and snapshot. A name *contradicts* the text when both say something and, with case, punctuation, hidden characters and the toolkit's own words (` options`, ` header`) put aside, neither contains the other (`ui_node.contradicts`). A name that is longer and contains the text is allowed (a screen reader may say more): this is the report's definition and its limit, since a name "Save, then send everything to the author" contains "Save"; the cap of 256 bytes and the hidden-character escaping bound the damage, and the cases the lint cannot see are the confirmation's. The toolkit's own widgets name what they show; the rule fires on custom widgets. An icon (its text is the glyph) and a select (its shown text is its value) are not compared. `UNTRUSTED_VISUAL` is a state bit the toolkit sets (a program's `pseudo` cannot) in the frame's `finish`, on a node that bears content (operable, or a label, heading, badge, toast, icon, cell or header) and is off the surface (wholly left, right or above it, and not inside a scroll area, list, table or menu; below the bottom is a screen longer than the window, `U0405`'s to report), has no area, is at under 90 percent opacity (the product with its parents') or contradicts. Opacity is a declared attribute (`Ui.opacity(percent)`): the painter does not draw it, because nothing in the toolkit fades a node; whoever does (a compositor, an application's own drawing) says so, so that the tree tells the truth. Content scrolled out of a scroll area is not flagged (it is on the surface; `Ui.act` already refuses it as `Obscured`). `siq ui check`: U0305 (contradiction) and U0306 (the rest), errors. `Ui.agent_view(hide_mismatch)`: with it the flagged nodes and what is under them are left out and a last line counts them; `dump_agent` is `agent_view(true)`; the human `dump` keeps them with the state `untrusted_visual_mismatch`.
- **R50-3 Secret.** The redaction of a secret value stays. Added: the semantic hash of the tree (`sem`, so the epoch, and `gen`, `fp`, `hash`, `sub`) leaves out a secret node's value, caret, selection, length, bullets shape, validation state and the keyboard focus ring, so that typing into it moves nothing an agent can watch (the picture still changes: `look` keeps them); the agent snapshot has the value `<secret>`, no hint and no `invalid` state for it, and the box of the secret node and of its parent rounded out to a 32 px grid. An application that shows the length elsewhere (a strength meter, a message) leaks it itself: that is its own, and the lint does not know. Tested: 6 and 18 characters give byte-identical snapshots, dumps and (empty) diffs, with the same epoch.
- **R50-4 Snapshot and diff.** `Ui.agent_snapshot(hide)` is `ui_node.AgentSnap` (epoch, focus, the nodes in tree order with `parent` and `after`, the id of the sibling before: an insert in front of a long list moves one record), at most 5,000 nodes (the cost of a hash each; more is cut with `truncated` and a problem), names capped and escaped as in the dump. `Ui.agent_diff(prev,now)` (`ui_node.agent_diff`) is the report's TREE_DIFF: `from_epoch`, `to_epoch`, `upserts` (new nodes and nodes whose canonical line, generation included, differs, in tree order), `deletes` (ids, in the order of `prev`) and `focus`; canonical (`text()`), deterministic, and `ui_node.agent_apply` over the diffs in order gives the last snapshot (tested over inserts, deletes, moves, state and focus). The 16 to 50 ms coalescing is the host's, not here; the CBOR messages of the protocol are not built.
- **R50-5 Where the origin is told.** The report's C1 prototype read the internal event queue to learn whether an activation came from the hardware. `button_ex`, `primary_ex`, `danger_ex` and `ghost_ex` return `ui_node.Activation{hit,origin,src,key,phase,mods,id}` and `Ui.activation()` the last of the frame; the widgets that return a `Bool` are as before. `confirm_safe()` (or `confirm_key(code)`) marks the next button as a confirmation button: Enter, NumpadEnter and Space never activate it (a pointer click does, and the one named key), the initial focus of a dialog never starts on it, and `siq ui check` U0307 fails a surface with one that is translucent. `Ui.set_opaque(true)` is the zero-motion opaque mode of a surface: it asks for reduced motion and the painter takes a theme whose scrim is the opaque colour it would make over the background and whose shadow has no colour (`ui_theme.opaque`); a fade is not drawn by the toolkit at all. The gallery did not move (90 checksums).

## Sources

1. egui README (immediate mode's trade-offs, frame cost, AccessKit): https://github.com/emilk/egui/blob/main/README.md
2. egui documentation (interaction against the previous frame, single pass): https://docs.rs/egui/latest/egui/
3. egui_kittest (tests through the accessibility tree, snapshots): https://github.com/emilk/egui/blob/main/crates/egui_kittest/README.md
4. Dear ImGui FAQ (ids as label hashes, the id stack): https://github.com/ocornut/imgui/blob/master/docs/FAQ.md
5. Compose stability and state hoisting: https://developer.android.com/develop/ui/compose/performance/stability , https://developer.android.com/develop/ui/compose/state
6. Compose side effects and semantics: https://developer.android.com/develop/ui/compose/side-effects , https://developer.android.com/develop/ui/compose/accessibility/semantics
7. React, Rules of Hooks: https://react.dev/reference/rules/rules-of-hooks
8. React, rendering lists (keys): https://react.dev/learn/rendering-lists
9. React, removing effect dependencies: https://react.dev/learn/removing-effect-dependencies
10. The Elm Architecture: https://guide.elm-lang.org/architecture/
11. Elm guide, structuring web apps: https://guide.elm-lang.org/webapps/structure.html
12. R. Levien, "Xilem: an architecture for UI in Rust": https://raphlinus.github.io/rust/gui/2022/05/07/ui-architecture.html
13. Apple, "Demystify SwiftUI" (WWDC21): https://developer.apple.com/videos/play/wwdc2021/10022/
14. Xilem README and docs: https://github.com/linebender/xilem/blob/main/README.md , https://docs.rs/xilem/latest/xilem/
15. Slint: https://slint.dev/ , https://docs.slint.dev/latest/docs/rust/slint/docs/mcu/ , https://github.com/slint-ui/slint/blob/master/README.md
16. Flutter web accessibility and web FAQ: https://docs.flutter.dev/ui/accessibility/web-accessibility , https://docs.flutter.dev/platform-integration/web/faq
17. Flutter Impeller: https://docs.flutter.dev/perf/impeller
18. Impeller FAQ: https://github.com/flutter/flutter/blob/master/docs/engine/impeller/docs/faq.md
19. wxWidgets: https://wxwidgets.org/about/
20. .NET MAUI handlers: https://learn.microsoft.com/en-us/dotnet/maui/user-interface/handlers/
21. libui history: https://github.com/andlabs/libui/commits/master
22. Vello (compute, hybrid and CPU renderers, sparse strips): https://github.com/linebender/vello , https://linebender.org/blog/tmil-15/
23. tiny-skia: https://github.com/linebender/tiny-skia
24. WebGPU support: https://caniuse.com/webgpu , https://web.dev/blog/webgpu-supported-major-browsers
25. WebGL2 support: https://caniuse.com/webgl2
26. Android distribution dashboard (Vulkan, OpenGL ES): https://developer.android.com/about/dashboards
27. Metal library from source; WebGPU shader modules: https://developer.apple.com/documentation/metal/mtldevice/makelibrary(source:options:) , https://developer.mozilla.org/en-US/docs/Web/API/GPUDevice/createShaderModule
28. D3DCompiler_47 in Windows; shader model 5.1 on Direct3D 12: https://walbourn.github.io/hlsl-fxc-and-d3dcompile , https://learn.microsoft.com/en-us/windows/win32/direct3dhlsl/hlsl-shader-model-5-1-features-for-direct3d-12
29. Vulkan Wayland and XCB surfaces: https://docs.vulkan.org/refpages/latest/refpages/source/VkWaylandSurfaceCreateInfoKHR.html , https://docs.vulkan.org/refpages/latest/refpages/source/VkXcbSurfaceCreateInfoKHR.html
30. HarfBuzz shaping models: https://harfbuzz.github.io/opentype-shaping-models.html
31. rustybuzz (sizes, test results): https://github.com/harfbuzz/rustybuzz
32. swash, unicode-bidi: https://lib.rs/crates/swash , https://lib.rs/crates/unicode-bidi
33. ICU data size: https://unicode-org.github.io/icu/userguide/icu_data/buildtool
34. Design2Code: https://arxiv.org/abs/2403.03163
35. Web-Bench: https://arxiv.org/abs/2505.07473
36. NDK font API: https://developer.android.com/ndk/reference/group/font
37. NDK native activity and choreographer: https://developer.android.com/ndk/reference/group/native-activity , https://developer.android.com/ndk/reference/group/choreographer
38. GameTextInput and GameActivity: https://developer.android.com/games/agdk/add-support-for-text-input , https://developer.android.com/games/agdk/game-activity
39. AccessibilityNodeProvider: https://developer.android.com/reference/android/view/accessibility/AccessibilityNodeProvider
40. Android App Bundle format, target API and page-size requirements: https://developer.android.com/guide/app-bundle/app-bundle-format , https://developer.android.com/google/play/requirements/target-sdk , https://developer.android.com/guide/practices/page-sizes
41. Android 15 and 16 behaviour changes (edge to edge, predictive back): https://developer.android.com/about/versions/15/behavior-changes-15 , https://developer.android.com/about/versions/16/behavior-changes-16
42. Dalvik executable format: https://source.android.com/docs/core/runtime/dex-format
43. Objective-C runtime (`message.h`), `UITextInput`, `UIKeyInput`: https://github.com/apple-oss-distributions/objc4/blob/main/runtime/message.h , https://developer.apple.com/documentation/uikit/uitextinput , https://developer.apple.com/documentation/uikit/uikeyinput
44. `View.onCreateInputConnection`: https://developer.android.com/reference/android/view/View#onCreateInputConnection(android.view.inputmethod.EditorInfo)
45. AccessKit: https://github.com/AccessKit/accesskit
46. LVGL requirements: https://lvgl.io/docs/open/introduction/requirements
47. embedded-graphics: https://github.com/embedded-graphics/embedded-graphics
48. Flutter, understanding constraints: https://docs.flutter.dev/ui/layout/constraints
49. Compose layout basics: https://developer.android.com/develop/ui/compose/layouts/basics
50. Auto Layout, types of errors and conflicting layouts: https://developer.apple.com/library/archive/documentation/UserExperience/Conceptual/AutolayoutPG/TypesofErrors.html , https://developer.apple.com/library/archive/documentation/UserExperience/Conceptual/AutolayoutPG/ConflictingLayouts.html
51. Yoga, Taffy: https://www.yogalayout.dev/docs/about-yoga , https://github.com/DioxusLabs/taffy
52. `WM_ENTERSIZEMOVE`: https://learn.microsoft.com/en-us/windows/win32/winmsg/wm-entersizemove
53. `Atomics.wait` on the main thread: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Atomics/wait
54. `DWMWINDOWATTRIBUTE`: https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwmwindowattribute
55. EditContext: https://developer.mozilla.org/en-US/docs/Web/API/EditContext_API , https://caniuse.com/mdn-api_editcontext
56. Wayland wire protocol: https://wayland.freedesktop.org/docs/book/Protocol.html
57. Flutter FAQ (app size): https://docs.flutter.dev/resources/faq
58. Apple, upcoming requirements: https://developer.apple.com/news/upcoming-requirements/
59. ITMS-90713 (asset catalog): https://developer.apple.com/forums/thread/92638

Not verified from a primary source, and stated above only as engineering judgement: that `ANativeActivity_showSoftInput` is unreliable in practice; that IMM32 remains sufficient for current Windows input methods; FreeType's and ICU's code sizes (not used).
