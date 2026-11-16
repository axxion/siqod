import * as http from "node:http";
import * as router from "./router.ts";
import { Store } from "./store.ts";

const STORE = new Store();

function serve(req: http.IncomingMessage, res: http.ServerResponse): void {
  const chunks: Buffer[] = [];
  req.on("data", (c: Buffer) => chunks.push(c));
  req.on("end", () => {
    const url = req.url ?? "/";
    const q = url.indexOf("?");
    const path = q < 0 ? url : url.slice(0, q);
    const query = q < 0 ? "" : url.slice(q + 1);
    const body = Buffer.concat(chunks).toString("utf-8");
    const [status, text] = router.handle(STORE, req.method ?? "GET", path, query, body);
    const data = Buffer.from(text, "utf-8");
    res.writeHead(status, { "Content-Type": "application/json", "Content-Length": data.length });
    if (status !== 204) res.write(data);
    res.end();
  });
}

http.createServer(serve).listen(Number(process.argv[2]), "127.0.0.1");
