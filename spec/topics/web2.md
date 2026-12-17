# Topic: web2 (requests with headers, the DOM in detail, delegation, watches, sockets, forms and uploads)

More of `std.web` (`siq topic web`), same effect `!web`, same rules: a handler is a closure the page calls back, one at a time, and state that handlers share is a `Shared[T]`. All of it runs on the fake page (`web.fake()`, below) on the interpreter and natively, and in a browser (`siq build --target wasm --web`). A page that uses none of it is built as before: the functions are linked only when reached. The test page is `compiler/tests/web/net.sq`.

## Requests

```
let req = web.request("POST", "/api/like").header("X-CSRF-Token", token).json(body).credentials("include").timeout(5000)
let call = web.fetch_with(req, |r| ..)       call.abort()
req: header(k, v) (same name replaces) body(s) json(s) form(f) credentials("omit" | "same-origin" | "include") cache(mode) redirect(mode) timeout(ms)
r:   r.status  r.ok (200 to 299)  r.body  r.header("Content-Type") -> Opt[Str] (any case)  r.headers() -> List[(Str, Str)]  r.reason
```

`done` runs once for every request: with `status` 0 and `reason` `"network"`, `"timeout"` or `"aborted"` (and `body` saying it too) when no answer came. `abort()` after the answer does nothing. Another origin shows only the headers it lists in `Access-Control-Expose-Headers`. `web.fetch` and `web.send` are unchanged.

## DOM

```
web.query_all(sel) -> List[Element]   el.query(sel) -> Opt   el.query_all(sel)   el.closest(sel) -> Opt (el itself first)   el.parent() -> Opt   el.children()
el.matches(sel)   el.contains(other)   el.same(other)   web.event_target() -> Opt[Element] (what the event was sent to; in a handler)
el.dataset_get("post-id") -> Opt[Str]   dataset_set(k, v)   (the attribute data-post-id)   el.classes()   has_class(c)   class_add(c)   class_remove(c)   class_toggle(c) -> Bool
el.on_delegate("click", ".like", |m| ..)    one handler on a list: m is the match (inside el, not el); web.event_target() is the clicked child
```

A handle is kept for each element given out (as `query` does): a page that makes thousands of them keeps them.

## Watching an element

```
let w = web.observe_intersection(el, |visible| ..)      w.stop()      web.observe_intersection_with(el, "200px", 0.5, f)  (margin, share that shows)
```

`IntersectionObserver`: the handler runs once at the start with where the element is, then at each change. For endless scrolling put a marker after the list and load more when it shows.

## Sockets and event streams

```
let s = web.websocket(url, || on_open, |m| on_message, |c| on_close)    s.send(text) -> Bool   s.send_bytes(bytes)   s.is_open()   s.close()   s.close_with(code, reason)
m: m.text  m.binary  m.bytes()          c: c.code  c.reason  c.clean
let e = web.event_source(url, |ev| ..)   web.event_source_with(url, ["like"], credentials, f)   e.close()
ev: ev.kind ("message", a name from the list, "open", "error")  ev.data  ev.last_id
```

`on_close` runs once at the end, also for a socket that never opened. An event stream that breaks gives `"error"`, then the browser connects again by itself (`"open"`); `close()` stops it. The handler slots are given back at the close (`web.handler_slots()`).

## Forms, files, uploads

```
let data = web.form_data(form_el)     web.form()     data.set(k, v)  append(k, v)  append_file(k, file)  get(k) -> Opt[Str]  len()
input_el.files() -> List[File{name, size, mime}]      file.read(|bytes| ..)   file.read_text(|s| ..)     req.form(data)  (the body is the multipart form)
let up = web.upload(url, data, |sent, total| .., |r| ..)     web.upload_with(req, data, on_progress, done)     up.abort()
```

`total` is 0 when the size is not known. The browser writes the multipart body and its boundary itself: give no `Content-Type`.

## On the fake page

```
pg.answer_reply(url, web_fake.reply(200, "{}").header("X-Seen", "yes"))   pg.answer_request(url, |req| ..)   pg.set_latency(ms)   pg.request_log() -> List[web_fake.Req]
req: method url body headers credentials cache redirect timeout form (name, text; a file gives its name) upload aborted   req.header(k)
pg.intersect(sel, visible)   pg.watches()   pg.set_files(sel, [web_fake.file(name, mime, text)])   web_fake.file_bytes(name, mime, bytes)   pg.set_upload_steps(n)
pg.sockets()  socket_url(i)  socket_open(i)  ws_sent(i)  ws_sent_bytes(i)  ws_receive(i, text)  ws_receive_bytes(i, b)  ws_close(i, code, reason)  ws_refuse(url)
pg.event_sources()  source_url(i)  source_closed(i)  sse_send(i, kind, data, id)  sse_drop(i)
```

Time passes only in `advance`, `frame`, `settle` and the events the test sends: a request answers after the latency (0 at first: at the next event), a socket opens and an event stream connects after it, an upload reports `n` steps 10 ms apart and then answers. A timeout and an abort cut a request as in a browser. `intersect` reports only a change (a watch starts out of view). Sockets and streams are scripted by index, in the order the program opened them.

## Handles, streamed bodies, mutations, `std.http` on a page, exports

```
el.release()      web.handle_count() -> Int      (window.siq.handles() in the page)
let st = web.fetch_stream(req, |piece: Bytes| .., |r| ..)     st.abort()       req.binary() -> r.bytes()
let w = web.observe_mutations(el, |m| ..)    web.observe_mutations_with(el, attributes, children, text, subtree, f)    w.stop()
m: m.kind ("attributes", "childList", "characterData")  m.name  m.value  m.added  m.removed      web.event_target() is the element that changed
web_task.send_with(req) -> Reply     web_task.stream(req) -> Stream: s.next() -> Opt[Bytes], s.reply(), s.abort()     web_task.next_mutation(el) -> Mutation
web_http.get(url)  post(url, body)  send(method, url, headers, body)  get_within(url, ms)  post_within  send_within     -> Res[http.Response, http.Err] !web !async
```

The page keeps the element of every handle the program holds, so a loop that makes or finds elements for ever must `release` them (a released handle, and every copy of it, is inert: the calls on it do nothing; a later `query` of the same element is a new handle). Nothing frees a handle by itself (a handle is a plain value that closures copy). Records of a mutation arrive after the code that made them returned, in order; the element is `web.event_target()` (a handle to release). `web_http` has the answers of `std.http` over `fetch` (for the body of a task): the address may be relative, a failure of the network, a refused name and a missing CORS permission are all `Net(Unreachable)` (the browser says no more), a time limit is `Net(Timeout)`, a request body must be UTF-8 (else `Err.Bad`), the headers of the answer are in lower case, and `std.http` itself (`!net`) stays refused on a page. A task that is cancelled while it waits (`Handle.cancel`, `task.with_deadline`) never sees the answer, but the request is not aborted (`defer` does not run on a cancel): give it its own limit with `_within`. `time.sleep` blocks the page (a program with `env` imports runs on its thread): wait with `web_task.wait`.

The page can call the module's `@export(host)` functions: `siq.exports.NAME` (numbers are `BigInt`) or `siq.call("NAME", 21, "text")` (a number becomes an `Int`, a text an object of the module that is released after the call, and the scheduler runs what the call started); the module calls the page through `window.siqImports = { env: { name(n) { .. } } }` set before the host script (`extern "host" { fn name(n: Int) -> Int }`). Both ways run on the same instance, and an export that uses `std.web` needs `!web` as any function.
