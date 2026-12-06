// Node's own `fetch` and `WebSocket` (undici) against the one-port server of src/hws.sq: HTTP requests, then a WebSocket, then HTTP
// again on the same server. `node node_hws.mjs PORT` prints `node: ...` lines; exit status 77 when this node has no WebSocket.
if (typeof WebSocket === "undefined") {
  console.log("node: no WebSocket in this node");
  process.exit(77);
}
const port = process.argv[2];
const out = (...a) => console.log("node:", ...a);
const base = `127.0.0.1:${port}`;
const text = async (path, init) => {
  const r = await fetch(`http://${base}${path}`, init);
  return `${r.status} ${await r.text()}`;
};
out("fetch", await text("/hello"));
out("fetch", await text("/echo?x=1", { method: "POST", body: "from node" }));
out("fetch", await text("/ws"));
await new Promise((resolve) => {
  const ws = new WebSocket(`ws://${base}/greet/node`, ["other", "chat"]);
  const inbox = [];
  let waiter = null;
  ws.onmessage = (e) => {
    inbox.push(e.data);
    if (waiter) { const w = waiter; waiter = null; w(); }
  };
  const next = async () => {
    while (!inbox.length) await new Promise((r) => (waiter = r));
    return inbox.shift();
  };
  ws.onopen = async () => {
    out("open", JSON.stringify(ws.protocol));
    out("greeting", JSON.stringify(await next()));
    ws.send("hello from node");
    out("echo", JSON.stringify(await next()));
    ws.send("x".repeat(60000));
    out("echo", (await next()).length);
    ws.close(1000, "done");
  };
  ws.onerror = () => out("error");
  ws.onclose = (e) => {
    out("close", e.code, JSON.stringify(e.reason), e.wasClean);
    resolve();
  };
});
out("fetch after", await text("/hello"));
out("fetch quit", await text("/quit"));
