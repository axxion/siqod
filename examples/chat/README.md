# chat

A small chat server and client over TCP with rooms. Each connection runs in its own task of one scope and the rooms are a `Shared` map; the tests run server and clients over a fake network.

    siq test
    siq run -- server              # listens on 127.0.0.1:7711
    siq run -- join lobby ada      # in a second terminal; Enter refreshes, /quit leaves

The protocol is lines of text: `ROOM NICK` first, then one message per line, each answered by `OK` and the lines you have not seen, or `ERR` and why. A room keeps its last 100 lines, a message is at most 512 characters, names at most 32.

This is a demonstration: it listens on the loopback address only and has no authentication, no encryption, no timeouts and no limit on the number of rooms.
