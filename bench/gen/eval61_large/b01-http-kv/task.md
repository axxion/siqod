# HTTP key-value server

Write a program that serves a small in-memory key-value store over HTTP on loopback.

Start: `PROGRAM PORT` (the port is the only argument; listen on `127.0.0.1:PORT`). The program runs until it is killed. Use only the language's standard library.

Routes (keys are non-empty, made of `[a-z0-9_-]`; values are the raw request body, any text):

| Request | Reply |
|---|---|
| `PUT /kv/KEY` | store the body; status `201` if the key is new, `200` if it replaced a value; body `ok` |
| `GET /kv/KEY` | `200` and the stored value exactly; `404` and `not found` if absent |
| `DELETE /kv/KEY` | `204` with no body; `404` and `not found` if absent |
| `GET /keys` | `200`, `Content-Type: application/json`, a JSON array of all keys in ascending order, no spaces: `["a","b"]` |
| `GET /keys?prefix=P` | the same, only keys starting with `P` |
| `GET /stats` | `200`, JSON `{"keys":N,"hits":H,"misses":M}` with no spaces: `N` is the number of keys now, `H` and `M` count `GET /kv/KEY` requests that found or did not find the key |
| any other method on a known path | `405` and `method not allowed` |
| any other path (including `/kv/` with no key) | `404` and `no route` |

Several clients may connect at the same time; each request must see the effects of the requests that completed before it.

Files: one program (entry point `main`). The tests start the program, talk HTTP/1.1 to it from Python and kill it.
