# HTTP API aggregator (a client)

Write a command-line program that reads a paginated JSON API and prints a report. Standard library only.

Start: `PROGRAM BASE_URL`, for example `http://127.0.0.1:8123` (no trailing slash).

1. Request `BASE_URL/items?page=1` with GET. A `200` reply is JSON: `{"items":[{"id":7,"category":"toys","price_cents":236,"qty":4}, ...],"next":"/items?page=2"}`. `next` is a path (with query) to append to `BASE_URL`, or `null` on the last page. Follow `next` until it is `null`; never invent page numbers or request more than needed.
2. The same `id` may appear on more than one page: count an item only the first time it is seen.
3. A `503` reply is retried once, at once, on the same path; a second `503` ends the run. Any other status than `200` (or a connection or JSON failure) ends the run without a retry. When a run ends this way print exactly one line, `error: PATH: status N` (`PATH` is the path with query as requested; for a refused connection or bad JSON write `connection failed` or `bad JSON` where `status N` is), print nothing else and do not request further pages.
4. Otherwise print, for each category in ascending name order, one line:
   `CATEGORY items=N units=Q revenue=D.CC`
   where `N` is the number of distinct items, `Q` the sum of `qty` and the revenue the sum of `price_cents*qty` written in dollars with two decimals (`5` cents is `0.05`; use integer arithmetic). Then a last line:
   `TOTAL pages=P items=N units=Q revenue=D.CC`
   with `P` the number of pages successfully read (retries not counted) and the other fields over all categories. With no items there are no category lines.

The exit status is not checked. The tests run a mock server on a free port and record the requests.
