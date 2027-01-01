# bench/versus: Siqod against Rust and Go on the same programs

One tool, `versus.py` (Python 3 standard library only; nothing is downloaded), that builds the same programs in Siqod, Rust and Go,
checks that their output is byte equal, times them, and writes a Markdown table and a JSON file that a reviewer can trust.

## Run it

```
# macOS (Apple silicon) or Linux, from the repository root; the Go column appears when `go` is on the PATH
python3 bench/versus/versus.py --siq /path/to/siq --out versus-out
# a quick check that everything runs (not a measurement)
python3 bench/versus/versus.py --siq /path/to/siq --div 50 --rounds 3 --smoke --out versus-out
# say why the rows more than 2x slower than Rust are slow
python3 bench/versus/versus.py --siq /path/to/siq --profile-why --out versus-out
```

Windows: `py -3 bench\versus\versus.py --siq C:\path\to\siq.exe --out versus-out`.

Options: `--rounds N` (at least 9), `--div D` (divide every size), `--only a,b` (program names), `--no-kernels`, `--kernels-only`,
`--no-compile` (skip compile time and binary size), `--no-rust`, `--no-go`, `--rustc PATH`, `--go PATH`, `--warm N` (warm compiles,
default 5), `--fresh-go-cache`, `--work DIR`, `--keep`. The tool removes its scratch directory when it ends.

## What is measured

- Programs: the ten of `bench/ai-written` (binary_trees, fannkuch_redux, fasta, k_nucleotide, mandelbrot, nbody, pidigits, regex_redux,
  reverse_complement, spectral_norm; their sizes come from `bench/ai-written/run.py`) and the seven of `kernels/`: `sort_lcg` (200,000
  LCG numbers sorted), `text_parse` (120,000 lines split and `parse_int`), `matmul_int` (300 x 300 `Int` product, nested lists),
  `json_roundtrip` (20,000 objects generated, printed and parsed), `str_map` (250,000 `String` keys inserted and looked up),
  `nested_inplace` (a `[[Float]]` updated in place with constant indices, 20 M times, in `main`) and `bump_call` (`fn bump(mut xs)`
  on a row of a `[[Float]]`, 20 M calls). The two micro cases have fixed arrays and slices as their Rust and Go twins.
- Build: `siq build`, `rustc -O` (`rustc` resolved with `rustup which rustc`, so the proxy is not measured), `go build` (with
  `GOTOOLCHAIN=local` and `GOPROXY=off`: nothing is fetched). A missing `rustc` or `go` skips its column with a line; it never fails.
- Output: one untimed run per language; the output must be byte equal to Siqod's (line ends and trailing white space aside). A
  language that differs is marked `INVALID` on that row and is never timed.
- Time: wall clock, at least 9 rounds, interleaved (A B C A B C ...), standard output to the null device. The table shows min /
  median / spread, where spread is the median over the minimum in percent, and the ratios Siqod/Rust and Siqod/Go of the minima and of
  the medians.
- Memory: the peak resident set of ONE process (Windows `PeakWorkingSetSize`; Linux and macOS `ru_maxrss` of the child from `wait4`
  inside `bench/targets/probe.c`, built with `cc`; never the cumulative `RUSAGE_CHILDREN`). Without a C compiler the tool falls back to
  Python's `wait4`, says so in the header, and the figures below about 10 MiB are not meaningful.
- Compile time: cold is the first build of the session, warm the median of `--warm` further builds. Go keeps a build cache, so its
  cold build is a link of a warm library unless `--fresh-go-cache` is given. Binary size is that of the executable. Startup is a
  hello world of each language (`examples/hello.sq`, `bench/targets/hello.rs`, `bench/targets/hello.go`), 20 interleaved runs.
- Load: before and after each program the tool reads the busy percentage of the machine (Windows `GetSystemTimes`, Linux
  `/proc/stat`, macOS `top`) and the load average; above 25 percent it waits (three times, 5 seconds) and looks again. A row that still ran
  on a loaded machine says `noisy`, and a time whose spread exceeds 10 percent is marked `~`. Nothing is hidden: repeat those on a quiet machine.
- `--profile-why`: for each program more than 2x slower than Rust (minima) it saves `why/NAME.profile.json` (`siq profile --json`) and
  `why/NAME.md` (the top functions by self time and the hottest 40 lines of their SIR, with the count of operations), next to the table.

## The Go twins

`go/NAME.go` for every program: idiomatic Go with the standard library only, the same algorithm, the same input and the same output as
the Siqod and Rust versions. The algorithms are the public descriptions of the Benchmarks Game programs of the same names, written from
scratch here (no code copied from there or from anywhere else). Where the standard library has the tool the program is about, Go uses it,
as Siqod does with its own library: `math/big` (pidigits), `regexp` (regex_redux), `crypto/sha256` (mandelbrot), `encoding/json`
(json_roundtrip), `sort`/`slices` and `map`. The float programs wrap each product in `float64()` where it meets an addition, because the
Go specification lets a compiler fuse `x*y + z` (it does on arm64) and the Rust and Siqod results round every operation; the explicit
conversion forbids the fusion, so the bits are the same on every machine. The Rust twin of `json_roundtrip` has its own small value
type, printer and parser (std-only Rust has no JSON).

## Test

`python3 bench/versus/tests/test_versus.py` checks the table parser, the output comparison, the statistics and the Markdown writer
against a sample run whose figures are made up, not measured (`tests/sample_run.json`, `tests/sample_table.md`).
