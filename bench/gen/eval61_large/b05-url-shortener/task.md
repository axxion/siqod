# URL shortener over HTTP

Write an HTTP server (standard library only). Start: `PROGRAM PORT`; listen on `127.0.0.1:PORT` until killed. State lives in memory. Clients may be concurrent. Every reply except the redirect has a JSON body (`Content-Type: application/json`); key order and spaces do not matter.

| Request | Reply |
|---|---|
| `POST /shorten`, body `{"url":"..."}` | new URL: `201` `{"code":C}`; a URL already known: `200` with its existing code |
| `GET /s/CODE` | `302` with header `Location: URL`, empty body; counts one hit |
| `GET /info/CODE` | `200` `{"code":C,"url":U,"hits":N}` |
| `GET /stats` | `200` `{"urls":N,"hits":H,"top":[{"code":C,"hits":N},...]}`: `N` URLs stored, `H` hits in total, `top` the (at most) 3 codes with the most hits, ties in creation order |

Codes are the number of stored URLs including the new one, written in base 36 with lower-case digits `0-9a-z`: `1`, `2`, ..., `9`, `a`, ..., `z`, `10`, `11`, ... A rejected request uses no number. The same URL text always gets the same code.

Validation of `POST /shorten`:
- the body is not a JSON object with a string member `url` (other members are ignored): `400` `{"error":"invalid json"}`;
- the URL does not start with `http://` or `https://` followed by at least one character, or contains a space: `400` `{"error":"invalid url"}`.

Other cases: an unknown code on `/s/` or `/info/` (any method): `404` `{"error":"not found"}`; a known code or `/shorten` or `/stats` with the wrong method (`/s` and `/info` accept only GET, `/shorten` only POST, `/stats` only GET): `405` `{"error":"method not allowed"}`; any other path: `404` `{"error":"not found"}`.

URLs may contain any characters JSON allows, including quotes and backslashes (they must come back unchanged in `Location` and in JSON).
