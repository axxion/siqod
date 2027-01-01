# Siqod against Rust and Go

- date: 2000-01-01 00:00; host: Made-up OS (artificial sample, not a measurement); cpus: 1
- Siqod: siq 0.0.0 (made up)
- Rust: rustc 0.0.0 (made up)
- Go: not available: column skipped
- repository commit: 00000000; rounds per number: 3; size divisor: 200
- peak memory: PeakWorkingSetSize of the process
- load before the first program: made up
- `~` marks a number whose spread is above 10 percent or that ran on a loaded machine: repeat it on a quiet one

## Run time (ms: min / median / spread)

| program | N | Siqod | Rust | Siqod/Rust min | Siqod/Rust med | load | output |
|---|---:|---:|---:|---:|---:|---|---|
| regex_redux | 50000 | 1000.0 / 1500.0 / 50.0%~ | 2000.0 / 2000.0 / 0.0% | 0.50x | 0.75x | noisy: busy ? before, ? after | equal |
| nbody | 95000 | 2000.0 / 2000.0 / 0.0% | 1000.0 / 1000.0 / 0.0% | 2.00x | 2.00x | quiet | equal |
| reverse_complement | 700000 | 3000.0 / 3000.0 / 0.0% | 6000.0 / 6000.0 / 0.0% | 0.50x | 0.50x | noisy: busy ? before, ? after | equal |
| spectral_norm | 22 | 4000.0 / 4000.0 / 0.0% | 2000.0 / 3000.0 / 50.0%~ | 2.00x | 1.33x | noisy: busy ? before, ? after | equal |
| k_nucleotide | 700000 | 5000.0 / 5000.0 / 0.0% | 10000.0 / 10000.0 / 0.0% | 0.50x | 0.50x | quiet | equal |
| pidigits | 180 | 6000.0 / 9000.0 / 50.0%~ | 3000.0 / 3000.0 / 0.0% | 2.00x | 3.00x | quiet | equal |
| fasta | 100000 | 7000.0 / 7000.0 / 0.0% | 14000.0 / 14000.0 / 0.0% | 0.50x | 0.50x | noisy: busy ? before, ? after | equal |
| fannkuch_redux | 10 | 8000.0 / 8000.0 / 0.0% | 4000.0 / 4000.0 / 0.0% | 2.00x | 2.00x | noisy: busy ? before, ? after | equal |
| mandelbrot | 15 | 9000.0 / 9000.0 / 0.0% | 18000.0 / 18000.0 / 0.0% | 0.50x | 0.50x | noisy: busy ? before, ? after | equal |
| binary_trees | 16 | 10000.0 / 10000.0 / 0.0% | 5000.0 / 5000.0 / 0.0% | 2.00x | 2.00x | noisy: busy ? before, ? after | equal |
| sort_lcg | 1000 | 11000.0 / 16500.0 / 50.0%~ | 22000.0 / 33000.0 / 50.0%~ | 0.50x | 0.50x | noisy: busy ? before, ? after | equal |
| text_parse | 600 | 12000.0 / 12000.0 / 0.0% | 6000.0 / 6000.0 / 0.0% | 2.00x | 2.00x | noisy: busy ? before, ? after | equal |
| matmul_int | 1 | 13000.0 / 13000.0 / 0.0% | 26000.0 / 26000.0 / 0.0% | 0.50x | 0.50x | noisy: busy ? before, ? after | equal |
| json_roundtrip | 100 | 14000.0 / 14000.0 / 0.0% | 7000.0 / 7000.0 / 0.0% | 2.00x | 2.00x | noisy: busy ? before, ? after | equal |
| str_map | 1250 | 15000.0 / 15000.0 / 0.0% | 30000.0 / 30000.0 / 0.0% | 0.50x | 0.50x | noisy: busy ? before, ? after | equal |
| nested_inplace | 100000 | 16000.0 / 24000.0 / 50.0%~ | 8000.0 / 8000.0 / 0.0% | 2.00x | 3.00x | noisy: busy ? before, ? after | equal |
| bump_call | 100000 | 17000.0 / 17000.0 / 0.0% | 34000.0 / 34000.0 / 0.0% | 0.50x | 0.50x | noisy: busy ? before, ? after | equal |

## Slowest rows first (Siqod time over the other language, minima)

- against Rust: text_parse 2.00x, spectral_norm 2.00x, pidigits 2.00x, nested_inplace 2.00x, nbody 2.00x, json_roundtrip 2.00x, fannkuch_redux 2.00x, binary_trees 2.00x, str_map 0.50x, sort_lcg 0.50x, reverse_complement 0.50x, regex_redux 0.50x, matmul_int 0.50x, mandelbrot 0.50x, k_nucleotide 0.50x, fasta 0.50x, bump_call 0.50x

- invalid rows (output differs from Siqod, never timed): none

## Peak memory (MiB, one process, median of the rounds)

| program | Siqod | Rust | Siqod/Rust |
|---|---:|---:|---:|
| regex_redux | 100.0 | 200.0 | 0.50x |
| nbody | 100.0 | 50.0 | 2.00x |
| reverse_complement | 100.0 | 200.0 | 0.50x |
| spectral_norm | 100.0 | 50.0 | 2.00x |
| k_nucleotide | 100.0 | 200.0 | 0.50x |
| pidigits | 100.0 | 50.0 | 2.00x |
| fasta | 100.0 | 200.0 | 0.50x |
| fannkuch_redux | 100.0 | 50.0 | 2.00x |
| mandelbrot | 100.0 | 200.0 | 0.50x |
| binary_trees | 100.0 | 50.0 | 2.00x |
| sort_lcg | 100.0 | 200.0 | 0.50x |
| text_parse | 100.0 | 50.0 | 2.00x |
| matmul_int | 100.0 | 200.0 | 0.50x |
| json_roundtrip | 100.0 | 50.0 | 2.00x |
| str_map | 100.0 | 200.0 | 0.50x |
| nested_inplace | 100.0 | 50.0 | 2.00x |
| bump_call | 100.0 | 200.0 | 0.50x |

## Compile time (ms: cold / warm median) and binary size (KiB)

| program | Siqod ms | Rust ms | Siqod KiB | Rust KiB |
|---|---:|---:|---:|---:|
| regex_redux | 1000 / 500 | 2000 / 1000 | 100.0 | 200.0 |
| nbody | 1000 / 500 | 2000 / 1000 | 100.0 | 200.0 |
| reverse_complement | 1000 / 500 | 2000 / 1000 | 100.0 | 200.0 |
| spectral_norm | 1000 / 500 | 2000 / 1000 | 100.0 | 200.0 |
| k_nucleotide | 1000 / 500 | 2000 / 1000 | 100.0 | 200.0 |
| pidigits | 1000 / 500 | 2000 / 1000 | 100.0 | 200.0 |
| fasta | 1000 / 500 | 2000 / 1000 | 100.0 | 200.0 |
| fannkuch_redux | 1000 / 500 | 2000 / 1000 | 100.0 | 200.0 |
| mandelbrot | 1000 / 500 | 2000 / 1000 | 100.0 | 200.0 |
| binary_trees | 1000 / 500 | 2000 / 1000 | 100.0 | 200.0 |
| sort_lcg | 1000 / 500 | 2000 / 1000 | 100.0 | 200.0 |
| text_parse | 1000 / 500 | 2000 / 1000 | 100.0 | 200.0 |
| matmul_int | 1000 / 500 | 2000 / 1000 | 100.0 | 200.0 |
| json_roundtrip | 1000 / 500 | 2000 / 1000 | 100.0 | 200.0 |
| str_map | 1000 / 500 | 2000 / 1000 | 100.0 | 200.0 |
| nested_inplace | 1000 / 500 | 2000 / 1000 | 100.0 | 200.0 |
| bump_call | 1000 / 500 | 2000 / 1000 | 100.0 | 200.0 |

(cold is the first build of this session, warm the median of the next builds; `go build` keeps a build cache, so its cold number is a cold link of a warm library unless `--fresh-go-cache` is given.)

## Startup: hello world (ms: min / median / spread), peak MiB, binary KiB

| language | ms | peak MiB | KiB |
|---|---:|---:|---:|
| Siqod | 1000.0 / 1500.0 / 50.0%~ | 100.0 | 100.0 |
| Rust | 2000.0 / 2000.0 / 0.0% | 200.0 | 200.0 |

