// A WebSocket client that is not ours either: node's built-in `WebSocket` (undici) against std.ws's server.
// `node node_client.mjs PORT` prints `node: ...` lines; exit status 77 when this node has no WebSocket.
if (typeof WebSocket === "undefined") {
  console.log("node: no WebSocket in this node");
  process.exit(77);
}
const port = process.argv[2];
const tag = (b) => {
  const crc = (() => {
    let c, table = [];
    for (let n = 0; n < 256; n++) {
      c = n;
      for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
      table[n] = c >>> 0;
    }
    let x = 0xffffffff;
    for (const v of b) x = table[(x ^ v) & 255] ^ (x >>> 8);
    return (x ^ 0xffffffff) >>> 0;
  })();
  return `${b.length}/${crc.toString(16).padStart(8, "0")}`;
};
const out = (...a) => console.log("node:", ...a);

function session(path, protocols, script) {
  return new Promise((resolve) => {
    const ws = new WebSocket(`ws://127.0.0.1:${port}${path}`, protocols);
    ws.binaryType = "arraybuffer";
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
      out(path, "open", JSON.stringify(ws.protocol));
      await script(ws, next);
    };
    ws.onerror = () => out(path, "error");
    ws.onclose = (e) => {
      out(path, "close", e.code, JSON.stringify(e.reason), e.wasClean);
      resolve();
    };
  });
}

await session("/chat?from=node", ["other", "chat"], async (ws, next) => {
  ws.send("hello from node");
  out("echo", JSON.stringify(await next()));
  ws.send("é☃\u{1f600}");
  out("echo", JSON.stringify(await next()));
  const bin = new Uint8Array(70000).map((_, i) => (i * 7 + 3) & 255);
  ws.send(bin);
  out("echo", tag(new Uint8Array(await next())));
  ws.send("x".repeat(60000));
  out("echo", (await next()).length);
  ws.send(new Uint8Array(0));
  out("echo", tag(new Uint8Array(await next())));
  // Over the server's limit of 70,000 bytes: it closes with 1009.
  ws.send("x".repeat(300000));
});
await session("/plain", [], async (ws, next) => {
  ws.send("no subprotocol");
  out("echo", JSON.stringify(await next()));
  ws.close();
});
await session("/closeme", [], async (ws, next) => {
  out("waiting for the server");
});
