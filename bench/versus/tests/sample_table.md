# Siqod against Rust and Go

- date: 2026-12-18 21:16; host: Windows 11 AMD64; cpus: 24
- Siqod: siq 0.0.1
- Rust: rustc 1.100.1 (20ddd0171 2026-11-25)
- Go: not available: column skipped
- repository commit: 403377be; rounds per number: 3; size divisor: 200
- peak memory: PeakWorkingSetSize of the process
- load before the first program: 24 cpus, busy 37%
- `~` marks a number whose spread is above 10 percent or that ran on a loaded machine: repeat it on a quiet one

## Run time (ms: min / median / spread)

| program | N | Siqod | Rust | Siqod/Rust min | Siqod/Rust med | load | output |
|---|---:|---:|---:|---:|---:|---|---|
| regex_redux | 50000 | 12.7 / 14.7 / 15.9%~ | 10.2 / 10.4 / 1.7% | 1.24x | 1.42x | noisy: busy ? before, ? after | equal |
| nbody | 95000 | 14.5 / 14.5 / 0.0% | 9.7 / 10.5 / 7.8% | 1.49x | 1.38x | quiet | equal |
| reverse_complement | 700000 | 14.2 / 14.3 / 0.6% | 9.7 / 10.2 / 5.5% | 1.48x | 1.41x | noisy: busy ? before, ? after | equal |
| spectral_norm | 22 | 4.1 / 4.3 / 3.9% | 5.5 / 6.3 / 13.8%~ | 0.74x | 0.68x | noisy: busy ? before, ? after | equal |
| k_nucleotide | 700000 | 12.4 / 12.6 / 1.5% | 11.9 / 11.9 / 0.4% | 1.04x | 1.05x | quiet | equal |
| pidigits | 180 | 4.4 / 4.7 / 6.5% | 5.8 / 6.0 / 3.2% | 0.76x | 0.79x | quiet | equal |
| fasta | 100000 | 9.5 / 9.8 / 3.1% | 10.7 / 11.0 / 3.2% | 0.89x | 0.89x | noisy: busy ? before, ? after | equal |
| fannkuch_redux | 10 | 424.1 / 436.0 / 2.8% | 451.9 / 501.6 / 11.0%~ | 0.94x | 0.87x | noisy: busy ? before, ? after | equal |
| mandelbrot | 15 | 5.8 / 6.0 / 3.5% | 8.0 / 8.2 / 2.8% | 0.73x | 0.73x | noisy: busy ? before, ? after | equal |
| binary_trees | 16 | 185.1 / 222.6 / 20.3%~ | 1066.4 / 1258.4 / 18.0%~ | 0.17x | 0.18x | noisy: busy ? before, ? after | equal |
| sort_lcg | 1000 | 9.4 / 16.4 / 74.1%~ | 10.3 / 10.8 / 5.2% | 0.91x | 1.51x | noisy: busy ? before, ? after | equal |
| text_parse | 600 | 5.4 / 5.7 / 6.0% | 6.8 / 8.0 / 17.3%~ | 0.79x | 0.72x | noisy: busy ? before, ? after | equal |
| matmul_int | 1 | 6.5 / 6.6 / 1.2% | 8.0 / 8.3 / 3.4% | 0.81x | 0.79x | noisy: busy ? before, ? after | equal |
| json_roundtrip | 100 | 6.6 / 6.6 / 0.8% | 8.3 / 9.6 / 16.5%~ | 0.79x | 0.69x | noisy: busy ? before, ? after | equal |
| str_map | 1250 | 5.1 / 5.2 / 1.6% | 7.0 / 8.7 / 24.0%~ | 0.73x | 0.60x | noisy: busy ? before, ? after | equal |
| nested_inplace | 100000 | 7.1 / 7.7 / 7.8% | 7.9 / 8.0 / 1.6% | 0.90x | 0.96x | noisy: busy ? before, ? after | equal |
| bump_call | 100000 | 8.8 / 8.9 / 0.2% | 9.8 / 10.0 / 2.9% | 0.91x | 0.88x | noisy: busy ? before, ? after | equal |

## Slowest rows first (Siqod time over the other language, minima)

- against Rust: nbody 1.49x, reverse_complement 1.48x, regex_redux 1.24x, k_nucleotide 1.04x, fannkuch_redux 0.94x, sort_lcg 0.91x, bump_call 0.91x, nested_inplace 0.90x, fasta 0.89x, matmul_int 0.81x, json_roundtrip 0.79x, text_parse 0.79x, pidigits 0.76x, spectral_norm 0.74x, str_map 0.73x, mandelbrot 0.73x, binary_trees 0.17x

- invalid rows (output differs from Siqod, never timed): none

## Peak memory (MiB, one process, median of the rounds)

| program | Siqod | Rust | Siqod/Rust |
|---|---:|---:|---:|
| regex_redux | 4.7 | 4.3 | 1.11x |
| nbody | 3.2 | 4.2 | 0.76x |
| reverse_complement | 5.9 | 4.2 | 1.42x |
| spectral_norm | 3.2 | 4.2 | 0.75x |
| k_nucleotide | 5.1 | 4.2 | 1.22x |
| pidigits | 3.2 | 4.2 | 0.76x |
| fasta | 3.6 | 4.2 | 0.84x |
| fannkuch_redux | 3.2 | 4.2 | 0.75x |
| mandelbrot | 3.2 | 4.2 | 0.76x |
| binary_trees | 11.2 | 12.0 | 0.93x |
| sort_lcg | 3.2 | 4.2 | 0.76x |
| text_parse | 3.3 | 4.2 | 0.77x |
| matmul_int | 3.2 | 4.2 | 0.75x |
| json_roundtrip | 3.3 | 4.3 | 0.78x |
| str_map | 3.4 | 4.4 | 0.78x |
| nested_inplace | 3.2 | 4.2 | 0.75x |
| bump_call | 3.2 | 4.2 | 0.75x |

## Compile time (ms: cold / warm median) and binary size (KiB)

| program | Siqod ms | Rust ms | Siqod KiB | Rust KiB |
|---|---:|---:|---:|---:|
| regex_redux | 800 / 863 | 1685 / 2683 | 108.5 | 139.0 |
| nbody | 595 / 663 | 2973 / 2029 | 115.0 | 163.0 |
| reverse_complement | 449 / 447 | 1419 / 1497 | 30.5 | 137.5 |
| spectral_norm | 494 / 495 | 1411 / 1918 | 44.5 | 161.0 |
| k_nucleotide | 462 / 435 | 1750 / 1808 | 33.0 | 137.5 |
| pidigits | 481 / 528 | 1747 / 1419 | 61.0 | 141.5 |
| fasta | 352 / 834 | 1578 / 1801 | 34.5 | 139.5 |
| fannkuch_redux | 633 / 740 | 1730 / 1660 | 31.5 | 136.5 |
| mandelbrot | 3685 / 5219 | 1711 / 1925 | 90.5 | 141.5 |
| binary_trees | 1141 / 892 | 1953 / 2178 | 32.0 | 137.0 |
| sort_lcg | 863 / 757 | 2307 / 2511 | 34.0 | 142.5 |
| text_parse | 519 / 800 | 2087 / 2257 | 38.0 | 140.5 |
| matmul_int | 848 / 607 | 2154 / 1848 | 31.5 | 139.0 |
| json_roundtrip | 661 / 793 | 2287 / 2853 | 120.0 | 150.0 |
| str_map | 677 / 774 | 3568 / 2723 | 46.0 | 142.0 |
| nested_inplace | 609 / 692 | 1857 / 1776 | 33.0 | 135.5 |
| bump_call | 518 / 914 | 1919 / 2034 | 31.5 | 135.5 |

(cold is the first build of this session, warm the median of the next builds; `go build` keeps a build cache, so its cold number is a cold link of a warm library unless `--fresh-go-cache` is given.)

## Startup: hello world (ms: min / median / spread), peak MiB, binary KiB

| language | ms | peak MiB | KiB |
|---|---:|---:|---:|
| Siqod | 5.1 / 6.4 / 25.2%~ | 3.1 | 19.0 |
| Rust | 7.1 / 8.3 / 17.5%~ | 4.2 | 127.5 |

