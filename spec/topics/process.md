# Topic: process (std.proc: run external tools and read what they print; take Ctrl+C and SIGTERM)

```siqod
// `verilator --version` prints `Verilator 5.020 2024-01-01 rev v5.020`: the version is the second word.
fn verilator_version()->Res[Str,Str]!proc{
    match proc.command("verilator").arg("--version").timeout(10000).output(){
        ok(o)=>{
            if o.status!=0{
                return err("verilator ended with status {o.status}: {o.stderr.text().unwrap_or("")}")
            }
            let words=o.stdout.text().unwrap_or("").trim().split(" ")
            if words.len()<2 or words[0]!="Verilator"{
                return err("unexpected answer")
            }
            ok(words[1])
        }
        err(e)=>err(e.message())
    }
}
```

```siqod
// Lint a file in a directory with a time limit, merging the two streams; keep what arrived when the tool hangs.
fn lint(dir:Str,file:Str)->Str!proc{
    let c=proc.command("verilator").args(["--lint-only","-Wall",file]).cwd(dir).env("LC_ALL","C").merge_stderr().timeout(60000)
    match c.output(){
        ok(o)=>o.stdout.text().unwrap_or("<not text>")
        err(proc.Err.Timeout(o))=>"timed out; so far: {o.stdout.text().unwrap_or("")}"
        err(e)=>e.message()
    }
}
```

- A `main` that returns an `Int` ends the program with it as the status (modulo 256: `-1` is 255; the same on the interpreter, native and wasm), one that returns a `Res` with status 1 on `err`; `proc.exit(n)` ends it at once.
- `proc.command(program)` makes a `proc.Command`; the methods return the changed command, nothing runs until `.output()` or `.status()`. `proc.output(program, args)` is `proc.command(program).args(args).output()`.
- Methods: `arg(a)`, `args(list)`, `env(name, value)` (a later call for a name replaces the earlier), `env_clear()` (only the variables set with `env`), `cwd(dir)`, `stdin(bytes)`, `timeout(ms)`, `max_output(bytes)`, `merge_stderr()`.
- `output() -> Res[proc.Output, proc.Err] !proc`. `proc.Output { status, signal, stdout: Bytes, stderr: Bytes, truncated }`: `status` is the exit status (a program killed by a signal: 128 plus the signal, which `signal` also holds; Windows: always 0 there). Output is bytes: `stdout.text()` is `none` when it is not UTF-8; a Windows tool prints `\r\n`.
- Standard output and standard error are read at the same time, so a tool that writes 100 MB to each does not stall. Each stream keeps at most `max_output` bytes (64 MiB at first); the rest is read and dropped and `truncated` is set. `merge_stderr()` sends both to the same pipe, in the order written (`stderr` is then empty).
- `stdin(bytes)` is written while the output is read, so a tool that answers before it has read everything does not stall either side; without `stdin` the tool reads an empty file (never this program's input). A tool that ends without reading its input is not an error.
- `timeout(ms)`: when the tool has not ended, it and everything it started are killed (a job on Windows, a process group on Unix) and the answer is `err(proc.Err.Timeout(output))` with what arrived. 0 is no limit.
- `proc.Err`: `NotFound(why)`, `Refused(why)` (a `.bat`, `.cmd` or `.com` file, a NUL in a name, a variable name that is empty or holds `=`), `Failed(why)` (the system could not start it, or the directory is missing), `Timeout(output)`, `Unsupported(why)`. `e.message()` is one line.
- The call ends when the tool itself ends: a grandchild that keeps the pipes open (a daemon the tool started) does not hold the answer back; what the tool wrote before it ended is returned.
- No shell is involved: each argument reaches the program as it is, whatever it holds. A name with no `/` or `\` is looked up in the `PATH` of this program (a `PATH` set with `env` reaches the tool, not the search; on Windows `.exe` is added, the working directory is never searched). The program is found before the directory changes: `command("./tool").cwd(dir)` runs the `tool` of this program's directory.
- `.status()` runs the tool as `proc.run` does (it shares this program's output and error; `Res[Int, proc.Err]`), with the arguments, environment, directory, input and time limit of the command. `proc.run(program, args)` stays: `Res[Int, Str]`.
- Native builds for Windows, Linux and macOS. `siq run` builds a program that starts one and runs it; `siq test` and `wasm` answer `err(proc.Err.Unsupported(..))`. `output` and `status` stop every task of `std.task` until the tool ends: `spawn` does not.
- A dependency needs `caps = [{ proc = ["verilator"] }]`; `proc.command("verilator")`, `proc.output` and `proc.spawn` must name the program as a string literal (`E0219`, `E0220`) as `proc.run` does; the fields of a command are private, so the literal is the program that runs.

## A tool that runs on: `spawn`

```siqod
fn follow()->Res[Int,Str]!proc!async{
    with tool=proc.command("ping").args(["-c","3","localhost"]).spawn().map_err(|e|e.message())?{
        loop{
            match tool.read_stdout_line(){
                ok(some(line))=>print(line)
                ok(none)=>break
                err(e)=>return err(e.message())
            }
        }
        tool.wait().map(|o|o.status).map_err(|e|e.message())
    }
}
```

- `c.spawn()`, `proc.spawn(program, args)` give `Res[proc.Child, proc.Err]`; copies are one program, so one task reads while another kills. `read_stdout_line()` (`ok(none)` at the end; not UTF-8 is read as Latin-1) and `wait()` (status, `stderr`, the unread `stdout`) are `!async`: other tasks run meanwhile. `try_wait()` (`ok(none)` while it runs), `kill()`, `id()`.
- Output is taken in only during these calls (a full pipe stops the tool). `kill` and `timeout` reach what the tool started on Windows, and on Unix with a `timeout`.
- End each with `wait`, `kill` or `with` (kills on leaving); a dropped handle leaves it running.
- Tests: `proc.Child.fake().says("a").warns("w").takes(20).exits(1)` (or `.hangs()`), on every backend and `--sim`.

## Signals: stop cleanly on Ctrl+C or SIGTERM

```siqod
use std.http
use std.task
use std.io
// Serves until Ctrl+C, SIGTERM, SIGHUP or Ctrl+Break: the requests in hand are answered, then `main` returns.
pub fn main()!proc!net!io!async!panic{
    let first=match proc.signals(){
        ok(s)=>s
        err(e)=>{
            io.print("no signals: {e.message()}")
            return
        }
    }
    let srv=http.listen("127.0.0.1",8080).unwrap()
    task.scope(|t|{
        t.spawn(||{
            var stop=first
            var got=stop.poll()
            while got.is_none(){
                task.sleep(50)
                got=stop.poll()
            }
            io.print("stopping on {got.unwrap()}")
            srv.shutdown(5000)
        })
        srv.serve(|req|http.reply(200,"hello {req.path}"))
    })
}
```

- `proc.signals() -> Res[proc.Signals, proc.Err] !proc` takes `Interrupt` (SIGINT, Ctrl+C), `Break` (SIGQUIT, Ctrl+Break), `Hangup` (SIGHUP, the console closed) and `Terminate` (SIGTERM, log-off and shutdown on Windows): from then on they are only noted. Call it first in `main`, before tasks on other threads (`SIQ_THREADS`); one `Signals` should poll in a program.
- `sg.poll() -> Opt[proc.Signal]` gives the next one that arrived (once; two of a kind before a poll are one) and never waits. `sg.wait(ms)` waits up to `ms` (negative: until one comes) and stops every task meanwhile: a server polls between `task.sleep` calls as above. `sg.restore()` gives the default back, so that the next Ctrl+C ends the program at once. `Signals` is a value: lend it as `mut` (`fn serve(mut stop:proc.Signals)`).
- A child gets the three standard streams and nothing else: on Linux and macOS every descriptor of this program is close-on-exec, on Windows the process is created with a handle list of the standard handles, so a listening socket or a file of the parent is not in the child, and closing it frees the port.
- Windows: Hangup and Terminate end the process a few seconds after the event whatever the program does, so shutdown must be quick; a program with no console is told of close, log-off and shutdown only.
- Tests: `var sg=proc.Signals.fake()`, `sg.raise(proc.Signal.Terminate)` makes one pending (the fake never waits: `wait` answers `none` when nothing is queued). `siq test` and `wasm` answer `err(proc.Err.Unsupported(..))` for the real one, as for `proc.command`.
- `cli.parse(spec, args())` (`std.cli`; spec lines `"-v --verbose  Print more"`, `"-n --count N  How many"`) answers `Err(text)` for help and for a mistake alike; to tell them, `cli.try_parse(spec, args())` gives `Err(cli.Stop)`: `Help(text)` (`-h` or `--help`: print it, `proc.exit(0)`) or `Bad(message)` (print it to `io.eprint`, `proc.exit(2)`); `stop.text()`, `stop.is_help()`. `cli.help(spec)` adds the line `-h, --help` unless the spec has `-h` or `--help` itself; then `parse` leaves it to the program as an ordinary flag (`a.flag("help")`).
