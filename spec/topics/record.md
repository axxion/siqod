# Topic: record and replay (`siq run --record`, `siq run --replay`)

A run of the real world that you can run again, bit for bit, on any machine: `--record FILE` writes every answer the host gave (a file read, a clock, a socket, the environment, random bytes) to a journal; `--replay FILE` serves them back in order and stops at the first difference. The program is the same compiled program; only the world under it changes. `--sim` (`siq topic sim`) is the other handler of the same interface: a seed decides the world, so the seed is its record.

```text
siq run app.sq --record run1.rec -- input.txt     # the real world; run1.rec is written, private (mode 0600)
siq run app.sq --replay run1.rec                  # no file, socket, clock or variable is touched
```

## What is recorded

Only calls that cross the host border: `fs`, `net` (sockets, DNS, the random source), `time` and `task` clocks, sleeps and polls, `env` (arguments and variables), standard input, `proc.exit`, and the output (`print`, `io.write`, `io.eprint`). Pure code is not seen. A replay serves the *answers*: a write, a connect and a sleep of the recorded run are not made again, so a replay needs no directory, no port, no variable and takes no time. Output is still printed (a replay prints what the run printed) and `proc.exit` still ends the process with its status. `net.fake`, `fs.memory()` and `time.fixed` are the program's own code and add no entries.

The program's arguments are an answer too (`env.args()`): replay with none. `siq run` without `--record` or `--replay` is unchanged.

## The journal (format 1)

Text, ASCII, one entry per line, written by the compiler and read by a compiler of the same format:

```text
SIQ-JOURNAL 1
H compiler=0.0.1 program=<32 hex> line-cap=16777216 file-cap=134217728
C 7 time.sys_sleep 1 4f1c9ab R u
C 8 net.sys_read_bytes 2 9d02e17 R(i4,y70696e67)
S 9 1 12
Z 9 <sha-256 of every byte before this line>
```

- `C seq name k digest R<answer>` or `E<text>`: a call. `k` counts the calls of that name, so the call key is `name#k` and the digest. The digest is 7 hex digits of SHA-256 over the canonical spelling of the arguments (`-` for none): it finds a changed argument, it is not a seal.
- `S seq k n`: a decision point of the scheduler (the library asked `sim.draw(n)`: which of `n` ready tasks, how late a timer). A real run answers -1 (first ready, no extra delay), so the order in which tasks run and finish is a function of the clocks and polls, which are entries; the `S` lines make a replay stop where the scheduler met another choice.
- A value has one spelling: `u` unit, `T` `F`, `i-5`, `g..` big, `c65` char, `f<16 hex>` float bits (every NaN is `7ff8000000000000`), `"text"` (a byte outside 33 to 126 is `\xHH`), `y<hex>` bytes, `[a,b]`, `(a,b)`, `V<tag>(..)`, `r1..5`.
- Caps: a line is at most 16 MiB and a file 128 MiB. A run that would pass them stops with an error and the journal has no `Z` line, so it cannot be replayed by mistake.

## What the replay checks

Before a line of the body is read: the size, the magic, the format (any other is refused, never guessed), that every byte is text, the size of each line, the `Z` line (so a cut or edited file is refused) and that it was recorded from this program (the digest of its tokens, imports included: comments, spaces and blank lines may change; a changed program is a new journal). Then, for every call: name, number and argument digest.

```text
error: replay stopped: entry 2, `time.sys_sleep` number 1: the arguments are not the recorded ones; recorded digest 31e2d0d, now 69b23a7; arguments now (9000000)
error: replay stopped: entry 5: the program called `fs.sys_read` number 2("a.txt") where the record has entry 5, `fs.sys_write` number 1: a call was added, dropped or moved
error: replay stopped: the program ended with 3 entries of the record not used; the next is entry 9, `net.sys_close` number 2
```

The message gives the entry, the call, both digests and the arguments of the program (numbers, and a short first text such as a path; other texts are only counted, bytes are not shown). Status 4 is a replay that diverged, 2 an unusable journal, 101 a trap as always.

## What it does not do

- The journal is **private**: answers are in the clear (a file read, an environment variable, a key read from a socket, random bytes). A replay must serve the same bytes, and the host cannot know which bytes a program will wrap in a `Secret` (the wrapper is made after the answer). Sampling is not a privacy control. Do not share it, commit it or put it in a bug report; the file is made with mode 0600 where the system has modes. `Secret` still hides the value from output, logs and traps in both runs.
- It records the interpreter's host calls. A program that opens file handles or starts a program runs as a native program under `siq run`, which has no host to record: `--record` refuses it. Native builds and `--target wasm` have no journal yet (a later item of `docs/tasks.md`).
- No snapshot of suspended tasks; a replay runs from the start (O(n) in the entries).
- `--record` and `--replay` do not go together and are not options of `siq test` (a simulated test has its seed). The file is not signed: a checksum finds damage, not forgery.
