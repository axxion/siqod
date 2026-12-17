# todo_web

A to-do list in a browser page and the small server it talks to, from one package: the page (`src/main.sq`) asks the server with `std.web_http` (`fetch`), and both use the same `Todo` type (`src/model.sq`).
Build the page: `siq build src/main.sq --target wasm --web -o dist/todo.wasm`. Run the server: `siq run src/server.sq -- 8080 dist`.
Open http://127.0.0.1:8080/ (`siq test src/model.sq` runs the rules of the list).
