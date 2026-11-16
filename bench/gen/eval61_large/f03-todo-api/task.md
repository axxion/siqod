# Repair: todo API

A small HTTP server (loopback, started as `PROGRAM PORT`, listening on `127.0.0.1:PORT`, standard library only) keeps a to-do list in memory. Bodies and replies are JSON; todos are `{"id":1,"title":"x","done":false}`.

| Request | Reply |
|---|---|
| `POST /todos` `{"title":"x"}` | `201` and the new todo; ids count up from 1 and are never reused. A missing, non-text or blank title, or a body that is not a JSON object: `400` `{"error":"title required"}` |
| `GET /todos` | `200`, array of all todos in id order; `?done=true` or `?done=false` keeps only those; any other `done` value is ignored |
| `GET /todos/ID` | `200` and the todo; `404` `{"error":"not found"}`; an id that is not a number: `400` `{"error":"bad id"}` |
| `PATCH /todos/ID` | JSON with `title` and/or `done`: change only those fields, `200` and the todo; `404` as above; invalid JSON `400` `{"error":"bad json"}` |
| `DELETE /todos/ID` | `204` with no body, or `404` as above |
| other methods on these paths | `405` `{"error":"method not allowed"}`; other paths `404` `{"error":"no route"}` |

Files (modules): `store` (the todos), `router` (requests to replies), `main` (the server).

Symptom: the server mostly works, but a client creating a todo does not get the status the table promises, after some deletions a new todo gets the same id as an earlier one, and asking for the todos that are not done does not return only those.

Fix the program so that it passes all the tests; the failing test output is given. Change as little as needed.
