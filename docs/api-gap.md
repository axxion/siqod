# Standard library gap against Python, Go and Rust (item 9.890)

What a model reaches for first when it writes Siqod is the name it knows from Python, Go or Rust. This sheet lists 421 common functions of the three standard libraries and what Siqod has for each, as measured against `siq api` and the specification (`spec/core.md`, `spec/siqod.llms.md`, `spec/topics`). The 307 functions that exist were compiled and run in `compiler/tests/lib/apigap_*.sq` (42 tests, interpreter and native); 15 of the missing ones have a working replacement in `apigap_workarounds.sq`. The numbers are those of the compiler of 2026-12-21; the table is a snapshot, not a contract: when a row is closed, the test of its family keeps the evidence.

| Language | Functions | SAME-NAME | OTHER-NAME | MISSING-EASY | MISSING-HARD | Right on the first try |
|---|---:|---:|---:|---:|---:|---:|
| Python | 201 | 50 | 88 | 58 | 5 | 24.9 percent |
| Go | 101 | 17 | 61 | 22 | 1 | 16.8 percent |
| Rust | 119 | 69 | 22 | 28 | 0 | 58.0 percent |
| All | 421 | 136 | 171 | 108 | 6 | 32.3 percent |

`MISSING-EASY` (108 of the 114 real gaps) means a few lines of plain Siqod; `MISSING-HARD` is `strftime` and `strptime` (a date format language), `permutations`, `combinations` and `lru_cache`. Rust is the closest (`Opt`, `Res`, `trim*`, `strip_*`, `map`, `filter`, `fold`, `chunks`, `windows` carry over); the surprises are `append` for `push`, `items` for `entries`, `strip` for `trim`, `dumps` for `encode`, `split_whitespace` for `split("")`, `math.pow` on a `Float` for `powf`, and `randint` (closed range) for `rand.int` (half open).

## Policy: no aliases

The language has one way to write a thing, so a second name for an existing function is refused (`List.append`, `Map.items`, `Str.strip`, `List.skip`, `Map.contains_key`). For an OTHER-NAME row the answer is one line in the Common mistakes table and a hint on the error (`E0403`, `E0400`: `no method append; did you mean push?`), not an alias. A new function is proposed only where Siqod has nothing, or where the library itself is lopsided.

## The gaps worth closing first (impact is how often times how likely the guess)

New functions (each a few lines, each with a family that already has the sibling):

- `Str.split_once` and `rsplit_once`, `Str.rfind`, `Str.count`, `Str.split_n`;
- `List.binary_search` (`Res[Int, Int]`: found, or the place to insert), `filter_map`, `flatten`, `partition`, `take_while`, `drop_while`, `scan`, `swap_remove`, `truncate`, `resize`, `starts_with` and `ends_with` (also `Bytes`);
- `List.extend` and `List.retain` (`Deque` and `Heap` have `extend`, `Deque` and `SlotMap` have `retain`), `Map.clear`, `Set.clear`, `Map.retain` (`List`, `Deque`, `Heap`, `SlotMap` have `clear`);
- `Set.of` (with `Map.of`, `Bytes.of`, `Buf.of`) and the set algebra `union`, `intersection`, `difference`;
- `std.path` (pure `join`, `basename`, `dirname`, `ext`, `clean`), `fs.is_dir` and `fs.is_file`;
- `regex.escape`, `Char.is_alnum`, `Int.isqrt` and `Int.lcm` (`bigint` has both), `Float.approx_eq` (`vec` has it);
- `date.format` and `date.parse_format` (the hard ones).

Spec sentences and error hints, no new function: `m.edit(k, default, f)` in the core; `rand.int(lo, hi)` is half open; `read_until(byte)` does not return the separator (Go and Rust do); `json.print` returns a `Str`; `Str.find` takes one argument and `Bytes.find` two.

## Names that split the library (from `siq api` over 134 modules, 1,743 functions, 3,740 methods, 937 types)

The share of the most common name in a family, and its entropy, over the whole library:

| Family | Names (count) | Share of the top name |
|---|---|---:|
| log and power | `pow` 5, `exp` 4, `log2` 3, `log10` 3, `powf` 3, `ln` 2, `log` 2 | 15.2 percent |
| add an element | `set` 14, `insert` 13, `put` 10, `add` 9, `push` 7, `extend` 7 | 21.9 percent |
| join | `extend` 7, `join` 5, `plus` 5, `merge` 5, `concat` 3 | 24.1 percent |
| length | `len` 31, `size` 12, `length` 10, `count` 9, `byte_len` 2 | 48.4 percent |
| reverse | `rev` 2 (`Str`), `reverse` and `reversed` (`List`) | 50.0 percent |
| membership | `contains` 13, `has` 6, `exists` 3 | 59.1 percent |
| empty | `is_empty` 15, `empty` 1 | 93.8 percent |

Checked cases: `math.log` against `x.ln()`; `Str.find(part)` against `Bytes.find(part, from)`; nine sort names on `List` (`sort`, `sorted`, `sort_by`, `sorted_by`, `sort_by_key`, `sorted_by_key`, `sort_cmp`, `sort_by_mut`, `sort_cmp_mut`); `first` and `last` on `List`, `front` and `back` on `Deque`, `peek` on `Heap`; `List.get(i)` (an `Opt`) against `List.at(i)` (traps); `plus` and `minus` on `Duration`, `Instant`, `Date`, `Bytes` and `List` against `add` and `wrap_add` elsewhere; `Char.to_str()` exists and `Int.to_str()` does not; `crypto.blake2b(data, len, key)` takes the length before the key.

## The table (421 functions: Python 201, Go 101, Rust 119)

Every `SAME-NAME` and `OTHER-NAME` row was checked against `siq api` and compiled and run in a block of the matching `apigap_*.sq` test.

### Python (201 functions, evidence: `compiler/tests/lib/apigap_python.sq`)

| Module/type | Function | Category | What a model writes | What Siqod has (`siq api`) | Spec | Note |
|---|---|---|---|---|---|---|
| `str` | `len(s)` | `SAME-NAME` | `s.len()` | `s.len()` | core.md | Character count (UTF-8) |
| `str` | `str.lower` | `SAME-NAME` | `s.lower()` | `s.lower()` | core.md | ASCII only; Unicode is unicode.lower(s) |
| `str` | `str.upper` | `SAME-NAME` | `s.upper()` | `s.upper()` | core.md | ASCII only; Unicode is unicode.upper(s) |
| `str` | `str.title` | `OTHER-NAME` | `s.title()` | `unicode.title(s)` | spec/topics | Not a Str method; lives in std.unicode |
| `str` | `str.capitalize` | `MISSING-EASY` | `s.capitalize()` | `-` | yok | Not in Str; unicode.title_first(s) exists only for Unicode titlecase |
| `str` | `str.swapcase` | `SAME-NAME` | `s.swapcase()` | `s.swapcase()` | core.md | ASCII swapcase |
| `str` | `str.casefold` | `OTHER-NAME` | `s.casefold()` | `unicode.casefold(s)` | spec/topics | Lives in std.unicode, not a Str method |
| `str` | `str.strip` | `OTHER-NAME` | `s.strip()` | `s.trim()` | core.md | Whitespace only; no custom chars arg |
| `str` | `str.lstrip` | `OTHER-NAME` | `s.lstrip()` | `s.trim_start()` | core.md | Whitespace only; no custom chars arg |
| `str` | `str.rstrip` | `OTHER-NAME` | `s.rstrip()` | `s.trim_end()` | core.md | Whitespace only; no custom chars arg |
| `str` | `str.removeprefix` | `OTHER-NAME` | `s.removeprefix(p)` | `s.strip_prefix(p)` | core.md | Returns Opt[Str] instead of Str |
| `str` | `str.removesuffix` | `OTHER-NAME` | `s.removesuffix(p)` | `s.strip_suffix(p)` | core.md | Returns Opt[Str] instead of Str |
| `str` | `str.split` | `SAME-NAME` | `s.split(sep)` | `s.split(sep)` | core.md | split("") splits whitespace runs; no maxsplit |
| `str` | `str.rsplit` | `MISSING-EASY` | `s.rsplit(sep, n)` | `-` | yok | No rsplit or maxsplit on Str |
| `str` | `str.splitlines` | `OTHER-NAME` | `s.splitlines()` | `s.lines()` | core.md | Drops \r and trailing empty line |
| `str` | `str.join` | `OTHER-NAME` | `sep.join(xs)` | `xs.join(sep)` | core.md | Method on List[Str], not Str |
| `str` | `str.replace` | `SAME-NAME` | `s.replace(a, b)` | `s.replace(a, b)` | core.md | Replaces all; no count limit parameter |
| `str` | `str.find` | `SAME-NAME` | `s.find(sub)` | `s.find(sub)` | core.md | Returns Opt[Int] char index |
| `str` | `str.rfind` | `MISSING-EASY` | `s.rfind(sub)` | `-` | yok | No reverse substring search on Str |
| `str` | `str.count` | `MISSING-EASY` | `s.count(sub)` | `-` | yok | No substring occurrence count on Str |
| `str` | `str.startswith` | `OTHER-NAME` | `s.startswith(p)` | `s.starts_with(p)` | core.md | snake_case vs Python no-underscore |
| `str` | `str.endswith` | `OTHER-NAME` | `s.endswith(p)` | `s.ends_with(p)` | core.md | snake_case vs Python no-underscore |
| `str` | `str.isdigit` | `MISSING-EASY` | `s.isdigit()` | `-` | yok | Exists on Char (c.is_digit()), not Str |
| `str` | `str.isalpha` | `MISSING-EASY` | `s.isalpha()` | `-` | yok | Exists on Char (c.is_alpha()), not Str |
| `str` | `str.isalnum` | `MISSING-EASY` | `s.isalnum()` | `-` | yok | Missing on both Char and Str |
| `str` | `str.isspace` | `MISSING-EASY` | `s.isspace()` | `-` | yok | Exists on Char (c.is_space()), not Str |
| `str` | `str.zfill` | `SAME-NAME` | `s.zfill(w)` | `s.zfill(w)` | siqod.llms.md | Also on Int |
| `str` | `str.ljust` | `OTHER-NAME` | `s.ljust(w)` | `s.pad_right(w)` | core.md | pad_right / pad_right_with |
| `str` | `str.rjust` | `OTHER-NAME` | `s.rjust(w)` | `s.pad_left(w)` | core.md | pad_left / pad_left_with |
| `str` | `str.center` | `MISSING-EASY` | `s.center(w)` | `-` | yok | No center padding on Str |
| `str` | `str.encode` | `OTHER-NAME` | `s.encode()` | `s.to_bytes()` | siqod.llms.md | UTF-8 bytes via to_bytes() |
| `str` | `str.format / f-string` | `OTHER-NAME` | `"{}".format(x)` | `"{x}"` | core.md | Interpolation only; no format specifiers |
| `list` | `list.append` | `OTHER-NAME` | `xs.append(x)` | `xs.push(x)` | core.md | High-frequency Python mismatch |
| `list` | `list.extend` | `OTHER-NAME` | `xs.extend(ys)` | `xs = xs + ys` | spec/topics | No in-place extend() on List (Deque/Heap have extend) |
| `list` | `list.insert` | `SAME-NAME` | `xs.insert(i, x)` | `xs.insert(i, x)` | core.md | Same name and arg order |
| `list` | `list.pop` | `SAME-NAME` | `xs.pop()` | `xs.pop()` | core.md | Returns Opt[T]; no index param (use remove(i)) |
| `list` | `list.remove(val)` | `OTHER-NAME` | `xs.remove(val)` | `xs.index_of(val) + xs.remove(i)` | core.md | Trap: List.remove takes index, not value! |
| `list` | `list.clear` | `SAME-NAME` | `xs.clear()` | `xs.clear()` | siqod.llms.md | Same name |
| `list` | `list.index` | `OTHER-NAME` | `xs.index(x)` | `xs.index_of(x)` | siqod.llms.md | Returns Opt[Int] |
| `list` | `list.count(x)` | `OTHER-NAME` | `xs.count(x)` | `xs.count(_ == x)` | core.md | List.count takes predicate closure, not value |
| `list` | `list.sort` | `SAME-NAME` | `xs.sort()` | `xs.sort()` | core.md | In-place as statement; sorted() for copy |
| `list` | `sorted(xs)` | `SAME-NAME` | `xs.sorted()` | `xs.sorted()` | core.md | Method on List |
| `list` | `list.reverse` | `SAME-NAME` | `xs.reverse()` | `xs.reverse()` | core.md | In-place; reversed() for copy |
| `list` | `reversed(xs)` | `SAME-NAME` | `xs.reversed()` | `xs.reversed()` | core.md | Method on List |
| `list` | `list.copy` | `OTHER-NAME` | `xs.copy()` | `let ys = xs` | core.md | Value semantics: assignment copies |
| `list` | `x in xs` | `OTHER-NAME` | `x in xs` | `xs.contains(x)` | core.md | Method contains(x) |
| `list` | `min/max/sum` | `SAME-NAME` | `xs.sum()` | `xs.min() / xs.max() / xs.sum()` | core.md | min/max return Opt[T] |
| `list` | `xs[a:b]` | `OTHER-NAME` | `xs[a:b]` | `xs[a..b]` | core.md | No negative indices or step |
| `dict` | `dict.get` | `SAME-NAME` | `m.get(k)` | `m.get(k) / m.get_or(k, d)` | core.md | get returns Opt[V]; get_or takes default |
| `dict` | `dict.setdefault` | `OTHER-NAME` | `m.setdefault(k, d)` | `m.edit(k, d, \|mut v\| ...)` | siqod.llms.md | Also m[k] += d starts at 0/""/[] |
| `dict` | `dict.pop` | `OTHER-NAME` | `m.pop(k)` | `m.remove(k)` | core.md | Map.remove returns Opt[V] |
| `dict` | `dict.update` | `MISSING-EASY` | `m.update(other)` | `-` | yok | Map.update(k, f) updates one key, not merge dict |
| `dict` | `dict.keys` | `SAME-NAME` | `m.keys()` | `m.keys()` | core.md | Sorted key order |
| `dict` | `dict.values` | `SAME-NAME` | `m.values()` | `m.values()` | core.md | Sorted key order |
| `dict` | `dict.items` | `OTHER-NAME` | `m.items()` | `m.entries()` | core.md | Very frequent Python mismatch |
| `dict` | `dict.clear` | `MISSING-EASY` | `m.clear()` | `-` | yok | No clear() on Map (reassign m = Map.new()) |
| `dict` | `dict.fromkeys` | `MISSING-EASY` | `Map.fromkeys(ks, v)` | `-` | yok | Loop or Map.of(ks.map(\|k\| (k, v))) |
| `dict` | `k in d` | `OTHER-NAME` | `k in m` | `m.contains(k)` | core.md | Method contains(k) |
| `dict` | `dict(pairs)` | `OTHER-NAME` | `Map.from(pairs)` | `Map.of(pairs)` | siqod.llms.md | Map.of takes List[(K, V)] |
| `set` | `set.add` | `OTHER-NAME` | `s.add(x)` | `s.insert(x)` | core.md | Returns Bool (true if newly added) |
| `set` | `set.remove / discard` | `SAME-NAME` | `s.remove(x)` | `s.remove(x)` | core.md | Returns Bool, never panics like Python remove |
| `set` | `set.clear` | `MISSING-EASY` | `s.clear()` | `-` | yok | No clear() on Set; reassign Set.new() |
| `set` | `set.union` | `MISSING-EASY` | `a.union(b)` | `-` | yok | Missing on Set; must loop and insert |
| `set` | `set.intersection` | `MISSING-EASY` | `a.intersection(b)` | `-` | yok | Missing on Set; must filter contains |
| `set` | `set.difference` | `MISSING-EASY` | `a.difference(b)` | `-` | yok | Missing on Set; must filter not contains |
| `set` | `set.symmetric_difference` | `MISSING-EASY` | `a.symmetric_difference(b)` | `-` | yok | Missing on Set |
| `set` | `set.issubset` | `MISSING-EASY` | `a.issubset(b)` | `-` | yok | a.to_list().all(\|x\| b.contains(x)) |
| `set` | `set.issuperset` | `MISSING-EASY` | `a.issuperset(b)` | `-` | yok | b.to_list().all(\|x\| a.contains(x)) |
| `set` | `set(xs)` | `MISSING-EASY` | `Set.of(xs)` | `-` | yok | No Set.of(xs) or Set.from_list(xs)! Map has Map.of |
| `itertools` | `itertools.chain` | `OTHER-NAME` | `chain(a, b)` | `a + b / xs.flat_map(\|x\| x)` | core.md | Eager List concatenation or flat_map |
| `itertools` | `itertools.islice` | `OTHER-NAME` | `islice(xs, a, b)` | `xs.drop(a).take(b - a)` | core.md | Or slice xs[a..b] |
| `itertools` | `itertools.takewhile` | `MISSING-EASY` | `xs.take_while(f)` | `-` | yok | Missing on List |
| `itertools` | `itertools.dropwhile` | `MISSING-EASY` | `xs.drop_while(f)` | `-` | yok | Missing on List |
| `itertools` | `itertools.groupby` | `OTHER-NAME` | `xs.groupby()` | `xs.runs()` | core.md | runs() groups consecutive equal items into (val, count) |
| `itertools` | `itertools.accumulate` | `MISSING-EASY` | `xs.scan(init, f)` | `-` | yok | Prefix sums / scan missing on List |
| `itertools` | `itertools.product` | `MISSING-EASY` | `product(a, b)` | `-` | yok | Cartesian product via flat_map |
| `itertools` | `itertools.permutations` | `MISSING-HARD` | `permutations(xs)` | `-` | yok | Not in stdlib |
| `itertools` | `itertools.combinations` | `MISSING-HARD` | `combinations(xs, k)` | `-` | yok | Not in stdlib |
| `itertools` | `itertools.repeat` | `OTHER-NAME` | `repeat(x, n)` | `[x] * n` | spec/topics | List repeat operator |
| `itertools` | `itertools.batched` | `OTHER-NAME` | `xs.batched(n)` | `xs.chunks(n)` | core.md | chunks(n) on List |
| `itertools` | `itertools.pairwise` | `OTHER-NAME` | `xs.pairwise()` | `xs.windows(2)` | spec/topics | windows(n) on List |
| `collections` | `Counter` | `OTHER-NAME` | `Counter(xs)` | `xs.counts()` | core.md | List.counts() -> Map[T, Int] |
| `collections` | `Counter.most_common` | `MISSING-EASY` | `c.most_common(k)` | `-` | yok | c.entries().sorted_by(\|a, b\| b.1 - a.1).take(k) |
| `collections` | `defaultdict` | `OTHER-NAME` | `defaultdict(int)` | `m[k] += d / m.edit(k, d, f)` | siqod.llms.md | m[k] += d auto-initializes 0, "", [] |
| `collections` | `deque.appendleft` | `OTHER-NAME` | `d.appendleft(x)` | `d.push_front(x)` | spec/topics | use std.deque |
| `collections` | `deque.popleft` | `OTHER-NAME` | `d.popleft()` | `d.pop_front()` | spec/topics | use std.deque |
| `collections` | `deque.rotate` | `MISSING-EASY` | `d.rotate(k)` | `-` | yok | Missing on deque.Deque |
| `collections` | `OrderedDict` | `OTHER-NAME` | `OrderedDict` | `OrdMap.new()` | core.md | Built-in OrdMap in core |
| `collections` | `namedtuple` | `OTHER-NAME` | `namedtuple` | `struct` | core.md | Native structs and tuples |
| `math` | `math.sqrt` | `SAME-NAME` | `math.sqrt(x)` | `math.sqrt(x)` | siqod.llms.md | Also x.sqrt() |
| `math` | `math.isqrt` | `OTHER-NAME` | `math.isqrt(n)` | `bigint.of(n).isqrt()` | siqod.llms.md | Exists on bigint.Big, missing on Int/math |
| `math` | `math.pow` | `OTHER-NAME` | `math.pow(x, y)` | `math.powf(x, y)` | core.md | Trap: math.pow is Int only; Float needs powf or ** |
| `math` | `math.exp` | `SAME-NAME` | `math.exp(x)` | `math.exp(x)` | siqod.llms.md | Also x.exp() |
| `math` | `math.log` | `SAME-NAME` | `math.log(x)` | `math.log(x) / x.ln()` | core.md | Natural log only (no base arg); method is ln() |
| `math` | `math.log2` | `SAME-NAME` | `math.log2(x)` | `math.log2(x)` | spec/topics | Also x.log2() |
| `math` | `math.log10` | `SAME-NAME` | `math.log10(x)` | `math.log10(x)` | spec/topics | Also x.log10() |
| `math` | `math.sin / cos / tan` | `SAME-NAME` | `math.sin(x)` | `math.sin / cos / tan` | siqod.llms.md | Also Float methods |
| `math` | `math.atan2` | `SAME-NAME` | `math.atan2(y, x)` | `math.atan2(y, x)` | spec/topics | Also y.atan2(x) |
| `math` | `math.floor / ceil / trunc` | `SAME-NAME` | `math.floor(x)` | `math.floor / ceil / trunc` | core.md | Returns Float (not Int like Python 3) |
| `math` | `math.fabs` | `OTHER-NAME` | `math.fabs(x)` | `math.abs_float(x) / x.abs()` | spec/topics | math.abs is Int only! |
| `math` | `math.gcd` | `SAME-NAME` | `math.gcd(a, b)` | `gcd(a, b) / math.gcd(a, b)` | core.md | Always in scope |
| `math` | `math.lcm` | `OTHER-NAME` | `math.lcm(a, b)` | `bigint.of(a).lcm(bigint.of(b))` | spec/topics | Only on bigint.Big, missing on Int/math |
| `math` | `math.factorial` | `MISSING-EASY` | `math.factorial(n)` | `-` | yok | (1..=n).prod() |
| `math` | `math.comb` | `MISSING-EASY` | `math.comb(n, k)` | `-` | yok | Binomial coefficient missing |
| `math` | `math.perm` | `MISSING-EASY` | `math.perm(n, k)` | `-` | yok | Missing |
| `math` | `math.hypot` | `SAME-NAME` | `math.hypot(x, y)` | `math.hypot(x, y)` | spec/topics | Overflow-safe |
| `math` | `math.radians / degrees` | `SAME-NAME` | `math.radians(d)` | `math.radians / degrees` | spec/topics | Same names |
| `math` | `math.isnan / isinf / isfinite` | `OTHER-NAME` | `math.isnan(x)` | `math.is_nan / is_inf / is_finite` | spec/topics | snake_case |
| `math` | `math.copysign` | `SAME-NAME` | `math.copysign(x, y)` | `math.copysign(x, y)` | spec/topics | Same name |
| `math` | `math.fmod / remainder` | `OTHER-NAME` | `math.remainder(x, y)` | `math.fmod(x, y) / math.rem(x, y)` | spec/topics | rem instead of remainder |
| `math` | `math.prod` | `SAME-NAME` | `xs.prod()` | `xs.prod()` | core.md | Method on List |
| `math` | `math.isclose` | `MISSING-EASY` | `math.isclose(a, b)` | `-` | yok | No Float approx_eq/is_close (vec has approx_eq) |
| `re` | `re.compile` | `SAME-NAME` | `regex.compile(p)` | `regex.compile(p)` | siqod.llms.md | Returns Res[Regex, Str] |
| `re` | `re.search` | `OTHER-NAME` | `re.search(s)` | `re.find(s)` | core.md | find() on compiled Regex |
| `re` | `re.match` | `OTHER-NAME` | `re.match(s)` | `re.matches(s)` | siqod.llms.md | matches() checks any match (not anchored at start like Python re.match!) |
| `re` | `re.fullmatch` | `MISSING-EASY` | `re.full_match(s)` | `-` | yok | Must wrap pattern in ^...$ or \A...\z |
| `re` | `re.findall` | `OTHER-NAME` | `re.findall(s)` | `re.find_all(s)` | spec/topics | snake_case; returns List[Match] |
| `re` | `re.finditer` | `OTHER-NAME` | `re.finditer(s)` | `re.find_iter(s)` | spec/topics | snake_case |
| `re` | `re.sub` | `OTHER-NAME` | `re.sub(repl, s)` | `re.replace(s, repl)` | core.md | Arg order is (text, with); no callback repl |
| `re` | `re.split` | `SAME-NAME` | `re.split(s)` | `re.split(s)` | core.md | Same name |
| `re` | `re.escape` | `MISSING-EASY` | `regex.escape(s)` | `-` | yok | Missing in std.regex! Needed to match literal user strings |
| `json` | `json.loads` | `OTHER-NAME` | `json.loads(s)` | `json.parse(s) / json.decode[T](s)` | core.md | parse -> Value, decode[T] -> typed |
| `json` | `json.dumps` | `OTHER-NAME` | `json.dumps(v)` | `json.print(v) / json.encode(x)` | core.md | json.print returns Str (not prints to stdout!) |
| `json` | `json.dumps(indent=2)` | `OTHER-NAME` | `json.dumps(v, 2)` | `json.pretty(v, 2)` | spec/topics | Separate pretty() function |
| `json` | `json.load / dump (file)` | `MISSING-EASY` | `json.load(path)` | `-` | yok | Combine fs.read_text + json.parse |
| `datetime` | `datetime.now / today` | `SAME-NAME` | `date.now()` | `date.now()` | siqod.llms.md | UTC Date under !time |
| `datetime` | `date.fromisoformat` | `OTHER-NAME` | `date.from_iso(s)` | `date.parse(s)` | core.md | Parses ISO 8601 into UTC Date |
| `datetime` | `date.isoformat` | `OTHER-NAME` | `d.isoformat()` | `d.iso()` | core.md | Shortened to iso() |
| `datetime` | `date.weekday` | `SAME-NAME` | `d.weekday()` | `d.weekday()` | sadece siq api | Check convention (1=Mon..7=Sun or 0-based) |
| `datetime` | `timedelta / d + td` | `OTHER-NAME` | `d + td` | `d.plus(secs) / d.since(other)` | spec/topics | Seconds Int, not Duration |
| `datetime` | `datetime.fromtimestamp` | `OTHER-NAME` | `date.from_timestamp(s)` | `date.from_unix(s) / from_millis(ms)` | sadece siq api | from_unix / from_millis |
| `datetime` | `datetime.timestamp` | `OTHER-NAME` | `d.timestamp()` | `d.unix() / d.millis()` | spec/topics | unix() / millis() |
| `datetime` | `datetime.strftime` | `MISSING-HARD` | `d.strftime(fmt)` | `-` | yok | No custom date formatting (only iso()) |
| `datetime` | `datetime.strptime` | `MISSING-HARD` | `date.strptime(s, fmt)` | `-` | yok | No custom date format parsing (only ISO parse) |
| `pathlib` | `Path.read_text` | `SAME-NAME` | `fs.read_text(p)` | `fs.read_text(p)` | core.md | Same name in std.fs |
| `pathlib` | `Path.write_text` | `SAME-NAME` | `fs.write_text(p, s)` | `fs.write_text(p, s)` | siqod.llms.md | Same name in std.fs |
| `pathlib` | `Path.read_bytes` | `SAME-NAME` | `fs.read_bytes(p)` | `fs.read_bytes(p)` | siqod.llms.md | Same name in std.fs |
| `pathlib` | `Path.write_bytes` | `SAME-NAME` | `fs.write_bytes(p, b)` | `fs.write_bytes(p, b)` | siqod.llms.md | Same name in std.fs |
| `pathlib` | `Path.exists` | `SAME-NAME` | `fs.exists(p)` | `fs.exists(p)` | core.md | Same name in std.fs |
| `pathlib` | `Path.is_dir / is_file` | `OTHER-NAME` | `fs.is_dir(p)` | `fs.metadata(p)?.is_dir` | siqod.llms.md | No shorthand fs.is_dir / fs.is_file |
| `pathlib` | `Path.mkdir` | `OTHER-NAME` | `fs.mkdir(p)` | `fs.create_dir(p)` | siqod.llms.md | Creates parents too |
| `pathlib` | `Path.unlink` | `OTHER-NAME` | `fs.unlink(p)` | `fs.remove(p)` | core.md | fs.remove / fs.remove_dir |
| `pathlib` | `Path.iterdir` | `OTHER-NAME` | `fs.iterdir(p)` | `fs.list_dir(p)` | siqod.llms.md | Sorted list of names |
| `pathlib` | `Path.rename` | `SAME-NAME` | `fs.rename(a, b)` | `fs.rename(a, b)` | siqod.llms.md | Same name |
| `os.path` | `os.path.join` | `MISSING-EASY` | `path.join(a, b)` | `-` | yok | No general std.path module! Only fs.join_within(root, rel) for safe relative paths |
| `os.path` | `os.path.basename` | `MISSING-EASY` | `path.basename(p)` | `-` | yok | No std.path module |
| `os.path` | `os.path.dirname` | `MISSING-EASY` | `path.dirname(p)` | `-` | yok | No std.path module |
| `os.path` | `os.path.splitext` | `MISSING-EASY` | `path.splitext(p)` | `-` | yok | No std.path module |
| `os.path` | `os.path.normpath` | `MISSING-EASY` | `path.normpath(p)` | `-` | yok | No std.path module |
| `os.path` | `os.path.abspath / isabs` | `MISSING-EASY` | `path.is_abs(p)` | `-` | yok | No std.path module or env.cwd() |
| `textwrap` | `textwrap.wrap` | `MISSING-EASY` | `textwrap.wrap(s, w)` | `-` | yok | No textwrap module |
| `textwrap` | `textwrap.fill` | `MISSING-EASY` | `textwrap.fill(s, w)` | `-` | yok | No textwrap module |
| `textwrap` | `textwrap.dedent` | `MISSING-EASY` | `textwrap.dedent(s)` | `-` | yok | No textwrap module |
| `textwrap` | `textwrap.indent` | `MISSING-EASY` | `textwrap.indent(s, p)` | `-` | yok | lines().map(\|l\| p + l).join("\n") |
| `string` | `string.ascii_lowercase` | `MISSING-EASY` | `string.ASCII_LOWER` | `-` | yok | Literal "abcdefghijklmnopqrstuvwxyz" |
| `string` | `string.ascii_uppercase` | `MISSING-EASY` | `string.ASCII_UPPER` | `-` | yok | Literal |
| `string` | `string.digits` | `MISSING-EASY` | `string.DIGITS` | `-` | yok | Literal "0123456789" |
| `string` | `string.Template` | `OTHER-NAME` | `template.substitute` | `template.render(t, data)` | spec/topics | std.template uses [[x]] with any Json value (Map or struct) |
| `functools` | `functools.reduce` | `OTHER-NAME` | `xs.reduce(f)` | `xs.fold(init, f)` | core.md | fold requires initial value |
| `functools` | `functools.partial` | `OTHER-NAME` | `partial(f, a)` | `\|b\| f(a, b)` | core.md | Closures cover partial application |
| `functools` | `functools.lru_cache` | `MISSING-HARD` | `@cache` | `-` | yok | No memoization decorator or LRU cache in std |
| `functools` | `functools.cmp_to_key` | `OTHER-NAME` | `cmp_to_key(cmp)` | `xs.sort_by(\|a, b\| ...)` | core.md | sort_by accepts key OR comparator directly |
| `heapq` | `heapq.heappush` | `OTHER-NAME` | `h.heappush(x)` | `h.push(x)` | core.md | use std.heap; note Heap.new() is MAX-heap, new_min() is MIN-heap |
| `heapq` | `heapq.heappop` | `OTHER-NAME` | `h.heappop()` | `h.pop()` | core.md | Returns Opt[T] |
| `heapq` | `heapq.heapify` | `OTHER-NAME` | `heap.heapify(xs)` | `heap.Heap.from_list_min(xs)` | spec/topics | from_list is max-heap, from_list_min is min-heap |
| `heapq` | `heapq.heappushpop` | `OTHER-NAME` | `h.heappushpop(x)` | `h.push_pop(x)` | spec/topics | snake_case |
| `heapq` | `heapq.heapreplace` | `OTHER-NAME` | `h.heapreplace(x)` | `h.replace(x)` | core.md | Shortened to replace |
| `heapq` | `heapq.nlargest / nsmallest` | `MISSING-EASY` | `heap.nlargest(k, xs)` | `-` | yok | xs.sorted().take(k) or Heap.from_list |
| `bisect` | `bisect.bisect_left` | `MISSING-EASY` | `xs.bisect_left(x)` | `-` | yok | No binary search on List! |
| `bisect` | `bisect.bisect_right` | `MISSING-EASY` | `xs.bisect_right(x)` | `-` | yok | No binary search on List! |
| `bisect` | `bisect.insort_left` | `MISSING-EASY` | `xs.insort_left(x)` | `-` | yok | Missing |
| `bisect` | `bisect.insort_right` | `MISSING-EASY` | `xs.insort_right(x)` | `-` | yok | Missing |
| `statistics` | `statistics.mean` | `MISSING-EASY` | `xs.mean()` | `-` | yok | hist.Hist has mean(), List[Float] does not |
| `statistics` | `statistics.median` | `MISSING-EASY` | `xs.median()` | `-` | yok | Missing on List |
| `statistics` | `statistics.mode` | `MISSING-EASY` | `xs.mode()` | `-` | yok | xs.counts().entries().max_by(_.1) |
| `statistics` | `statistics.stdev` | `MISSING-EASY` | `xs.stdev()` | `-` | yok | Missing |
| `statistics` | `statistics.variance` | `MISSING-EASY` | `xs.variance()` | `-` | yok | Missing |
| `statistics` | `statistics.quantiles` | `OTHER-NAME` | `xs.quantile(p)` | `hist.Hist.percentile(p)` | spec/topics | Approximate HDR histogram in std.hist (Int only) |
| `random` | `random.random` | `OTHER-NAME` | `rand.random()` | `rand.float()` | spec/topics | use std.rand; !rand |
| `random` | `random.randint` | `OTHER-NAME` | `rand.randint(a, b)` | `rand.int(a, b + 1)` | core.md | Trap: rand.int(lo, hi) is half-open [lo, hi), Python randint is inclusive! |
| `random` | `random.randrange` | `OTHER-NAME` | `rand.randrange(n)` | `rand.below(n) / rand.int(lo, hi)` | spec/topics | below(n) for [0, n) |
| `random` | `random.choice` | `SAME-NAME` | `rand.choice(xs)` | `rand.choice(xs)` | spec/topics | Returns Opt[T] |
| `random` | `random.shuffle` | `SAME-NAME` | `rand.shuffle(mut xs)` | `rand.shuffle(mut xs)` | spec/topics | Requires mut xs |
| `random` | `random.sample` | `MISSING-EASY` | `rand.sample(xs, k)` | `-` | yok | Missing; shuffle + take(k) |
| `random` | `random.randbytes` | `OTHER-NAME` | `rand.randbytes(n)` | `rand.bytes(n)` | siqod.llms.md | Shortened to bytes(n) |
| `hashlib` | `hashlib.sha256` | `SAME-NAME` | `hash.sha256(s)` | `hash.sha256(s) / crypto.sha256(b)` | spec/topics | hash.sha256 returns hex Str; crypto.sha256 returns Bytes |
| `hashlib` | `hashlib.sha384` | `SAME-NAME` | `crypto.sha384(b)` | `crypto.sha384(b)` | sadece siq api | In std.crypto (Bytes) |
| `hashlib` | `hashlib.sha512` | `SAME-NAME` | `crypto.sha512(b)` | `crypto.sha512(b)` | spec/topics | In std.crypto (Bytes) |
| `hashlib` | `hashlib.sha3_256` | `SAME-NAME` | `sha3.sha3_256(b)` | `sha3.sha3_256(b)` | spec/topics | Separate std.sha3 module |
| `hashlib` | `hashlib.blake2b` | `SAME-NAME` | `crypto.blake2b(b)` | `crypto.blake2b(data, out_len, key)` | spec/topics | Requires explicit out_len and key (note arg order: data, len, key) |
| `hashlib` | `hashlib.pbkdf2_hmac` | `OTHER-NAME` | `crypto.pbkdf2_hmac` | `crypto.pbkdf2(alg, pw, salt, iters, len)` | spec/topics | Shortened to pbkdf2 |
| `base64` | `base64.b64encode` | `OTHER-NAME` | `base64.b64encode(s)` | `base64.encode(s) / encode_bytes(b, false)` | core.md | encode(Str) and encode_bytes(Bytes, url_safe) |
| `base64` | `base64.b64decode` | `OTHER-NAME` | `base64.b64decode(s)` | `base64.decode(s) / decode_bytes(s)` | core.md | Strict RFC 4648; decode_lenient for relaxed |
| `base64` | `base64.urlsafe_b64encode` | `OTHER-NAME` | `base64.urlsafe_encode(s)` | `base64.encode_url(s)` | sadece siq api | No padding |
| `base64` | `base64.urlsafe_b64decode` | `OTHER-NAME` | `base64.urlsafe_decode(s)` | `base64.decode(s)` | core.md | decode accepts both standard and URL-safe |
| `csv` | `csv.reader` | `OTHER-NAME` | `csv.reader(s)` | `csv.parse(s) / csv.parse_lines(s)` | core.md | Eager parse into List[List[Str]] |
| `csv` | `csv.writer` | `OTHER-NAME` | `csv.writer(rows)` | `csv.write(rows)` | core.md | Returns CSV Str |
| `csv` | `csv.DictReader` | `MISSING-EASY` | `csv.parse_maps(s)` | `-` | yok | No header-to-Map reader in std.csv |
| `argparse` | `ArgumentParser / add_argument` | `OTHER-NAME` | `cli.Parser.new()` | `cli.parse(spec, argv)` | core.md | Declarative line-based spec list |
| `argparse` | `parse_args` | `OTHER-NAME` | `cli.parse_args(spec)` | `cli.parse(spec, args()) / cli.try_parse` | spec/topics | try_parse distinguishes Help vs Bad |
| `argparse` | `format_help` | `OTHER-NAME` | `cli.format_help(spec)` | `cli.help(spec)` | spec/topics | Shortened to cli.help |

### Go (101 functions, evidence: `compiler/tests/lib/apigap_go.sq`)

| Module/type | Function | Category | What a model writes | What Siqod has (`siq api`) | Spec | Note |
|---|---|---|---|---|---|---|
| `strings` | `strings.Contains` | `SAME-NAME` | `s.contains(sub)` | `s.contains(sub)` | core.md | Method on Str |
| `strings` | `strings.HasPrefix` | `OTHER-NAME` | `s.has_prefix(p)` | `s.starts_with(p)` | core.md | Rust-style starts_with |
| `strings` | `strings.HasSuffix` | `OTHER-NAME` | `s.has_suffix(p)` | `s.ends_with(p)` | core.md | Rust-style ends_with |
| `strings` | `strings.Index` | `OTHER-NAME` | `s.index(sub)` | `s.find(sub)` | core.md | Returns Opt[Int] char index (not byte index) |
| `strings` | `strings.LastIndex` | `MISSING-EASY` | `s.last_index(sub)` | `-` | yok | No rfind / last_index on Str |
| `strings` | `strings.Count` | `MISSING-EASY` | `s.count(sub)` | `-` | yok | No substring count on Str |
| `strings` | `strings.Split` | `SAME-NAME` | `s.split(sep)` | `s.split(sep)` | core.md | Method on Str |
| `strings` | `strings.SplitN` | `MISSING-EASY` | `s.split_n(sep, n)` | `-` | yok | No bounded split on Str (very common for key=val) |
| `strings` | `strings.Fields` | `OTHER-NAME` | `s.fields()` | `s.split("")` | core.md | Hidden idiom: split("") splits on whitespace runs |
| `strings` | `strings.Join` | `SAME-NAME` | `xs.join(sep)` | `xs.join(sep)` | core.md | Method on List[Str] |
| `strings` | `strings.Replace(n)` | `MISSING-EASY` | `s.replace_n(a, b, n)` | `-` | yok | Str.replace always replaces all occurrences |
| `strings` | `strings.ReplaceAll` | `OTHER-NAME` | `s.replace_all(a, b)` | `s.replace(a, b)` | core.md | replace() replaces all |
| `strings` | `strings.ToLower` | `OTHER-NAME` | `s.to_lower()` | `s.lower() / unicode.lower(s)` | core.md | ASCII lower() on Str, Unicode in std.unicode |
| `strings` | `strings.ToUpper` | `OTHER-NAME` | `s.to_upper()` | `s.upper() / unicode.upper(s)` | core.md | ASCII upper() on Str, Unicode in std.unicode |
| `strings` | `strings.TrimSpace` | `OTHER-NAME` | `s.trim_space()` | `s.trim()` | core.md | trim() trims ASCII whitespace |
| `strings` | `strings.Trim(cutset)` | `MISSING-EASY` | `s.trim_chars(cs)` | `-` | yok | No custom cutset trim on Str |
| `strings` | `strings.TrimPrefix` | `OTHER-NAME` | `s.trim_prefix(p)` | `s.strip_prefix(p)` | core.md | Returns Opt[Str]; Go returns Str unchanged |
| `strings` | `strings.TrimSuffix` | `OTHER-NAME` | `s.trim_suffix(p)` | `s.strip_suffix(p)` | core.md | Returns Opt[Str] |
| `strings` | `strings.Repeat` | `SAME-NAME` | `s.repeat(n)` | `s.repeat(n)` | core.md | Also s * n |
| `strings` | `strings.EqualFold` | `OTHER-NAME` | `s.equal_fold(o)` | `unicode.eq_fold(a, b)` | spec/topics | In std.unicode |
| `strings` | `strings.Cut` | `MISSING-EASY` | `s.cut(sep)` | `-` | yok | Extremely useful key=value split_once; missing on Str! |
| `strings` | `strings.Builder` | `OTHER-NAME` | `strings.Builder` | `var s = ""; s += ... / List[Str].concat()` | siqod.llms.md | In-place Str += or List[Str].concat() |
| `strconv` | `strconv.Atoi` | `OTHER-NAME` | `strconv.atoi(s)` | `s.parse_int()` | core.md | Returns Opt[Int]; int() defaults to 0 |
| `strconv` | `strconv.Itoa` | `OTHER-NAME` | `n.to_str()` | `"{n}"` | core.md | No Int.to_str() method; use string interpolation |
| `strconv` | `strconv.ParseInt(base)` | `OTHER-NAME` | `s.parse_int_radix(b)` | `s.parse_radix(b)` | spec/topics | Also parse_int_prefixed() for 0x/0o/0b |
| `strconv` | `strconv.ParseFloat` | `SAME-NAME` | `s.parse_float()` | `s.parse_float()` | core.md | Returns Opt[Float] |
| `strconv` | `strconv.FormatInt(base)` | `OTHER-NAME` | `n.format_int(b)` | `n.radix(b) / n.hex() / n.bin()` | core.md | Base 2..36 |
| `strconv` | `strconv.FormatFloat` | `OTHER-NAME` | `x.format_float(n)` | `x.fixed(n)` | core.md | Fixed decimals; shortest via interpolation |
| `strconv` | `strconv.ParseBool` | `MISSING-EASY` | `s.parse_bool()` | `-` | yok | Missing on Str |
| `strconv` | `strconv.FormatBool` | `OTHER-NAME` | `b.to_str()` | `"{b}"` | core.md | Interpolation |
| `strconv` | `strconv.Quote` | `OTHER-NAME` | `s.quote()` | `s.quoted()` | spec/topics | Str.quoted() exists in core! |
| `sort` | `sort.Ints / Strings` | `OTHER-NAME` | `sort.ints(xs)` | `xs.sort()` | core.md | Generic List.sort() |
| `sort` | `sort.Slice` | `OTHER-NAME` | `xs.sort_slice(f)` | `xs.sort_by(f)` | core.md | Accepts Bool less-than comparator like Go! |
| `sort` | `sort.SliceStable` | `OTHER-NAME` | `xs.sort_stable(f)` | `xs.sort_by(f)` | core.md | List.sort_by is always stable |
| `sort` | `sort.Search` | `MISSING-EASY` | `sort.search(n, f)` | `-` | yok | No binary search / partition_point in std |
| `sort` | `sort.IsSorted` | `MISSING-EASY` | `xs.is_sorted()` | `-` | yok | Missing on List |
| `sort` | `sort.Reverse` | `OTHER-NAME` | `sort.reverse(xs)` | `xs.sorted().reversed()` | core.md | Or sort_by(\|a, b\| a > b) |
| `slices` | `slices.Contains` | `SAME-NAME` | `xs.contains(x)` | `xs.contains(x)` | core.md | Method on List |
| `slices` | `slices.Index` | `OTHER-NAME` | `xs.index(x)` | `xs.index_of(x)` | siqod.llms.md | Returns Opt[Int] |
| `slices` | `slices.Sort` | `SAME-NAME` | `xs.sort()` | `xs.sort()` | core.md | Method on List |
| `slices` | `slices.SortFunc` | `OTHER-NAME` | `xs.sort_func(f)` | `xs.sort_by(f)` | core.md | Accepts key, Int diff, Order, or Bool |
| `slices` | `slices.Reverse` | `SAME-NAME` | `xs.reverse()` | `xs.reverse()` | core.md | In-place; reversed() for copy |
| `slices` | `slices.Clone` | `OTHER-NAME` | `xs.clone()` | `let ys = xs` | core.md | Value semantics |
| `slices` | `slices.Compact` | `OTHER-NAME` | `xs.compact()` | `xs.runs().map(\|p\| p.0)` | core.md | unique() deduplicates globally in first-seen order; runs() deduplicates adjacent |
| `slices` | `slices.Equal` | `OTHER-NAME` | `slices.equal(a, b)` | `a == b` | core.md | Eq trait on List |
| `slices` | `slices.Min / Max` | `SAME-NAME` | `xs.min() / xs.max()` | `xs.min() / xs.max()` | core.md | Returns Opt[T] |
| `slices` | `slices.BinarySearch` | `MISSING-EASY` | `xs.binary_search(x)` | `-` | yok | Missing on List! |
| `slices` | `slices.Chunk` | `OTHER-NAME` | `xs.chunk(n)` | `xs.chunks(n)` | core.md | Plural chunks |
| `slices` | `slices.Delete(i, j)` | `MISSING-EASY` | `xs.delete(i, j)` | `-` | yok | Only single-index remove(i); range delete is xs[0..i] + xs[j..xs.len()] |
| `maps` | `maps.Clone` | `OTHER-NAME` | `m.clone()` | `let m2 = m` | core.md | Value semantics |
| `maps` | `maps.Copy` | `MISSING-EASY` | `maps.copy(dst, src)` | `-` | yok | Loop over src.entries() |
| `maps` | `maps.DeleteFunc` | `MISSING-EASY` | `m.retain(f)` | `-` | yok | Deque/SlotMap have retain(), Map does not! |
| `maps` | `maps.Equal` | `OTHER-NAME` | `maps.equal(a, b)` | `a == b` | core.md | Eq on Map |
| `maps` | `maps.Keys` | `SAME-NAME` | `m.keys()` | `m.keys()` | core.md | Method on Map |
| `maps` | `maps.Values` | `SAME-NAME` | `m.values()` | `m.values()` | core.md | Method on Map |
| `bytes` | `bytes.Equal` | `OTHER-NAME` | `bytes.equal(a, b)` | `a == b` | core.md | Eq on Bytes |
| `bytes` | `bytes.Contains` | `OTHER-NAME` | `b.contains(sub)` | `b.find(sub, 0).is_some()` | core.md | Bytes has find(part, from) (2 args, unlike Str.find(part)), no contains() |
| `bytes` | `bytes.Index` | `OTHER-NAME` | `b.index(sub)` | `b.find(sub, 0)` | core.md | Returns Opt[Int]; requires start offset 0 |
| `bytes` | `bytes.Split` | `MISSING-EASY` | `b.split(sep)` | `-` | yok | Missing on Bytes |
| `bytes` | `bytes.Join` | `OTHER-NAME` | `Bytes.join(xs, sep)` | `Bytes.join_all(xs)` | spec/topics | No separator argument in Bytes.join_all |
| `bytes` | `bytes.Buffer.WriteString` | `OTHER-NAME` | `b.write_str(s)` | `b.put_text(s)` | spec/topics | use std.bytebuf |
| `bytes` | `bytes.Buffer.WriteByte` | `OTHER-NAME` | `b.write_byte(x)` | `b.push(x)` | core.md | use std.bytebuf |
| `bytes` | `bytes.Buffer.Bytes` | `OTHER-NAME` | `b.bytes()` | `b.finish()` | spec/topics | finish() returns Bytes |
| `bufio` | `bufio.NewReader` | `OTHER-NAME` | `fs.BufReader.new(f)` | `fs.buf_reader(f)` | spec/topics | Function fs.buf_reader(f) |
| `bufio` | `Reader.ReadString(delim)` | `OTHER-NAME` | `r.read_until(b)` | `r.read_until(b)` | spec/topics | Takes byte Int, excludes delimiter (unlike Go ReadString) |
| `bufio` | `Reader.ReadLine` | `SAME-NAME` | `r.read_line()` | `r.read_line()` | core.md | Also io.read_line() for stdin |
| `bufio` | `bufio.NewScanner (lines)` | `OTHER-NAME` | `r.scanner()` | `r.lines() / fs.for_each_line(p, f)` | spec/topics | Streaming callback or BufReader.lines() |
| `bufio` | `bufio.NewWriter` | `OTHER-NAME` | `fs.BufWriter.new(f)` | `fs.buf_writer(f)` | spec/topics | Function fs.buf_writer(f) |
| `bufio` | `Writer.Flush` | `SAME-NAME` | `w.flush()` | `w.flush()` | spec/topics | Same name |
| `path` | `path.Join` | `MISSING-EASY` | `path.join(a, b)` | `-` | yok | Only fs.join_within(root, rel) for untrusted rel paths |
| `path` | `path.Base` | `MISSING-EASY` | `path.base(p)` | `-` | yok | No std.path |
| `path` | `path.Dir` | `MISSING-EASY` | `path.dir(p)` | `-` | yok | No std.path |
| `path` | `path.Ext` | `MISSING-EASY` | `path.ext(p)` | `-` | yok | No std.path |
| `path` | `path.Clean` | `MISSING-EASY` | `path.clean(p)` | `-` | yok | No std.path |
| `path` | `path.Split` | `MISSING-EASY` | `path.split(p)` | `-` | yok | No std.path |
| `time` | `time.Now` | `SAME-NAME` | `time.now()` | `time.now()` | siqod.llms.md | Monotonic Instant (wall time is time.unix_millis or date.now) |
| `time` | `time.Since` | `OTHER-NAME` | `time.since(t)` | `time.elapsed(t)` | siqod.llms.md | elapsed(start) instead of since(start); Instant.since(earlier) also exists |
| `time` | `time.Sleep` | `SAME-NAME` | `time.sleep(d)` | `time.sleep(d)` | siqod.llms.md | Takes time.Duration |
| `time` | `time.UnixMilli` | `OTHER-NAME` | `time.unix_milli()` | `time.unix_millis()` | siqod.llms.md | Plural unix_millis |
| `time` | `Duration.Milliseconds` | `OTHER-NAME` | `d.milliseconds()` | `d.millis()` | siqod.llms.md | Shortened to millis() |
| `time` | `Duration.Seconds` | `OTHER-NAME` | `d.seconds()` | `d.secs()` | spec/topics | Returns Int secs (not Float like Go) |
| `time` | `Time.Add` | `OTHER-NAME` | `t.add(d)` | `t.plus(d)` | spec/topics | plus/minus instead of add/sub |
| `time` | `Time.Sub` | `OTHER-NAME` | `t2.sub(t1)` | `t2.since(t1)` | spec/topics | Instant.since |
| `time` | `Time.Format` | `MISSING-HARD` | `d.format(layout)` | `-` | yok | Only date.Date.iso() |
| `time` | `time.Parse` | `OTHER-NAME` | `time.parse(layout, s)` | `date.parse(s)` | core.md | ISO 8601 only, in std.date |
| `errors` | `errors.New` | `OTHER-NAME` | `errors.new(s)` | `err(s)` | core.md | Res[T, E] with err(...) |
| `errors` | `errors.Is` | `OTHER-NAME` | `errors.is(e, k)` | `match e / e.kind() == k` | spec/topics | Typed enums + match |
| `errors` | `errors.As` | `OTHER-NAME` | `errors.as(e)` | `match e { ... }` | core.md | Pattern matching |
| `errors` | `errors.Join` | `MISSING-EASY` | `errors.join(es)` | `-` | yok | List of errors |
| `regexp` | `regexp.Compile` | `SAME-NAME` | `regex.compile(p)` | `regex.compile(p)` | siqod.llms.md | Module is regex (not regexp) |
| `regexp` | `regexp.MustCompile` | `OTHER-NAME` | `regex.must_compile(p)` | `regex.compile(p).unwrap()` | siqod.llms.md | Chain .unwrap() |
| `regexp` | `Regexp.MatchString` | `OTHER-NAME` | `re.match_string(s)` | `re.matches(s)` | siqod.llms.md | Shortened to matches(s) |
| `regexp` | `Regexp.FindString` | `OTHER-NAME` | `re.find_string(s)` | `re.find(s)` | core.md | Returns Opt[Match] |
| `regexp` | `Regexp.FindAllString` | `OTHER-NAME` | `re.find_all_string(s)` | `re.find_all(s)` | spec/topics | Returns List[Match] |
| `regexp` | `Regexp.ReplaceAllString` | `OTHER-NAME` | `re.replace_all(s, r)` | `re.replace(s, r)` | core.md | Shortened to replace |
| `regexp` | `Regexp.Split` | `SAME-NAME` | `re.split(s)` | `re.split(s)` | core.md | No n limit arg |
| `regexp` | `regexp.QuoteMeta` | `MISSING-EASY` | `regex.quote_meta(s)` | `-` | yok | No regex.escape / quote_meta |
| `encoding/json` | `json.Marshal` | `OTHER-NAME` | `json.marshal(x)` | `json.encode(x)` | core.md | encode returns Str |
| `encoding/json` | `json.MarshalIndent` | `OTHER-NAME` | `json.marshal_indent` | `json.pretty(json.to_value(x), n)` | spec/topics | pretty takes json.Value |
| `encoding/json` | `json.Unmarshal` | `OTHER-NAME` | `json.unmarshal(s)` | `json.decode[T](s)` | core.md | Generic decode[T] |
| `encoding/json` | `json.Valid` | `OTHER-NAME` | `json.valid(s)` | `json.parse(s).is_ok()` | core.md | Check parse().is_ok() |

### Rust (119 functions, evidence: `compiler/tests/lib/apigap_rust.sq`)

| Module/type | Function | Category | What a model writes | What Siqod has (`siq api`) | Spec | Note |
|---|---|---|---|---|---|---|
| `Iterator` | `Iterator::map` | `SAME-NAME` | `xs.map(f)` | `xs.map(f)` | core.md | Eager on List |
| `Iterator` | `Iterator::filter` | `SAME-NAME` | `xs.filter(f)` | `xs.filter(f)` | core.md | Eager on List |
| `Iterator` | `Iterator::filter_map` | `MISSING-EASY` | `xs.filter_map(f)` | `-` | yok | Very common in Rust; missing on List! |
| `Iterator` | `Iterator::flat_map` | `SAME-NAME` | `xs.flat_map(f)` | `xs.flat_map(f)` | core.md | Same name |
| `Iterator` | `Iterator::flatten` | `MISSING-EASY` | `xs.flatten()` | `-` | yok | Missing on List (use flat_map(\|x\| x)) |
| `Iterator` | `Iterator::fold` | `SAME-NAME` | `xs.fold(init, f)` | `xs.fold(init, f)` | core.md | Same name and arg order |
| `Iterator` | `Iterator::reduce` | `MISSING-EASY` | `xs.reduce(f)` | `-` | yok | Missing on List (only fold with init) |
| `Iterator` | `Iterator::for_each` | `SAME-NAME` | `xs.for_each(f)` | `xs.for_each(f)` | siqod.llms.md | Same name |
| `Iterator` | `Iterator::any` | `SAME-NAME` | `xs.any(f)` | `xs.any(f)` | core.md | Same name |
| `Iterator` | `Iterator::all` | `SAME-NAME` | `xs.all(f)` | `xs.all(f)` | core.md | Same name |
| `Iterator` | `Iterator::count` | `OTHER-NAME` | `xs.count()` | `xs.len() / xs.count(pred)` | core.md | List.count takes predicate; total count is len() |
| `Iterator` | `Iterator::sum` | `SAME-NAME` | `xs.sum()` | `xs.sum()` | core.md | Same name |
| `Iterator` | `Iterator::product` | `OTHER-NAME` | `xs.product()` | `xs.prod()` | core.md | Shortened to prod() |
| `Iterator` | `Iterator::find` | `MISSING-EASY` | `xs.find(pred)` | `-` | yok | Very frequent Rust method; missing on List! (must filter().first() or loop) |
| `Iterator` | `Iterator::position` | `MISSING-EASY` | `xs.position(pred)` | `-` | yok | Missing on List! (only index_of(val) exists) |
| `Iterator` | `Iterator::enumerate` | `SAME-NAME` | `xs.enumerate()` | `xs.enumerate()` | core.md | Same name |
| `Iterator` | `Iterator::zip` | `SAME-NAME` | `xs.zip(ys)` | `xs.zip(ys)` | core.md | Same name |
| `Iterator` | `Iterator::take` | `SAME-NAME` | `xs.take(n)` | `xs.take(n)` | core.md | Same name |
| `Iterator` | `Iterator::skip` | `OTHER-NAME` | `xs.skip(n)` | `xs.drop(n)` | core.md | Haskell/Kotlin name drop() instead of Rust skip() |
| `Iterator` | `Iterator::take_while` | `MISSING-EASY` | `xs.take_while(f)` | `-` | yok | Missing on List |
| `Iterator` | `Iterator::skip_while` | `MISSING-EASY` | `xs.skip_while(f)` | `-` | yok | Missing on List |
| `Iterator` | `Iterator::chain` | `OTHER-NAME` | `xs.chain(ys)` | `xs + ys` | spec/topics | List + operator |
| `Iterator` | `Iterator::rev` | `OTHER-NAME` | `xs.rev()` | `xs.reversed()` | core.md | Inconsistency: Str uses rev(), List uses reversed()! |
| `Iterator` | `Iterator::min / max` | `SAME-NAME` | `xs.min() / xs.max()` | `xs.min() / xs.max()` | core.md | Returns Opt[T] |
| `Iterator` | `Iterator::min_by_key / max_by_key` | `OTHER-NAME` | `xs.max_by_key(f)` | `xs.max_by(f) / xs.min_by(f)` | core.md | min_by/max_by take key OR comparator |
| `Iterator` | `Iterator::partition` | `MISSING-EASY` | `xs.partition(f)` | `-` | yok | Missing on List |
| `Iterator` | `Iterator::step_by` | `MISSING-EASY` | `xs.step_by(n)` | `-` | yok | Missing on List and ranges |
| `Vec` | `Vec::new` | `OTHER-NAME` | `List.new()` | `[]` | core.md | No List.new() constructor! Only literal [] |
| `Vec` | `Vec::with_capacity` | `SAME-NAME` | `List.with_capacity(n)` | `List.with_capacity(n)` | siqod.llms.md | Same name |
| `Vec` | `Vec::len` | `SAME-NAME` | `xs.len()` | `xs.len()` | core.md | Same name |
| `Vec` | `Vec::is_empty` | `SAME-NAME` | `xs.is_empty()` | `xs.is_empty()` | core.md | Same name |
| `Vec` | `Vec::push` | `SAME-NAME` | `xs.push(x)` | `xs.push(x)` | core.md | Same name |
| `Vec` | `Vec::pop` | `SAME-NAME` | `xs.pop()` | `xs.pop()` | core.md | Same name |
| `Vec` | `Vec::insert` | `SAME-NAME` | `xs.insert(i, x)` | `xs.insert(i, x)` | core.md | Same name |
| `Vec` | `Vec::remove` | `SAME-NAME` | `xs.remove(i)` | `xs.remove(i)` | core.md | Same name |
| `Vec` | `Vec::swap_remove` | `MISSING-EASY` | `xs.swap_remove(i)` | `-` | yok | Missing on List (O(1) removal) |
| `Vec` | `Vec::clear` | `SAME-NAME` | `xs.clear()` | `xs.clear()` | siqod.llms.md | Same name |
| `Vec` | `Vec::truncate` | `MISSING-EASY` | `xs.truncate(n)` | `-` | yok | Deque has truncate(n), List does not! |
| `Vec` | `Vec::retain` | `MISSING-EASY` | `xs.retain(f)` | `-` | yok | Deque/SlotMap have retain(f), List does not! (use xs = xs.filter(f)) |
| `Vec` | `Vec::dedup` | `OTHER-NAME` | `xs.dedup()` | `xs.unique() / xs.runs()` | core.md | unique() deduplicates globally preserving first-seen order; runs() deduplicates adjacent |
| `Vec` | `Vec::extend` | `MISSING-EASY` | `xs.extend(ys)` | `-` | yok | Deque/Heap have extend(ys), List does not! (use xs = xs + ys) |
| `Vec` | `Vec::resize` | `MISSING-EASY` | `xs.resize(n, v)` | `-` | yok | Missing on List |
| `Vec` | `Vec::split_off` | `MISSING-EASY` | `xs.split_off(i)` | `-` | yok | Missing on List |
| `Vec` | `Vec::drain` | `MISSING-EASY` | `xs.drain()` | `-` | yok | Heap has drain(), List does not |
| `Vec` | `Vec::sort / sort_by / sort_by_key` | `SAME-NAME` | `xs.sort_by_key(f)` | `xs.sort() / sort_by(f) / sort_by_key(f)` | spec/topics | All three exist |
| `Vec` | `Vec::binary_search` | `MISSING-EASY` | `xs.binary_search(x)` | `-` | yok | Missing on List! |
| `String` | `String::new` | `OTHER-NAME` | `Str.new()` | `""` | core.md | Empty literal "" |
| `String` | `str::len` | `SAME-NAME` | `s.len()` | `s.len() / s.byte_len()` | spec/topics | Subtle: Rust len() is bytes; Siqod len() is chars, byte_len() is bytes |
| `String` | `str::is_empty` | `SAME-NAME` | `s.is_empty()` | `s.is_empty()` | core.md | Same name |
| `String` | `String::push_str` | `OTHER-NAME` | `s.push_str(t)` | `s += t` | core.md | Use += operator |
| `String` | `str::chars` | `SAME-NAME` | `s.chars()` | `s.chars()` | core.md | Returns List[Char] |
| `String` | `str::bytes / as_bytes` | `OTHER-NAME` | `s.as_bytes()` | `s.to_bytes() / s.bytes()` | siqod.llms.md | to_bytes() -> Bytes, bytes() -> List[Int] |
| `String` | `str::lines` | `SAME-NAME` | `s.lines()` | `s.lines() / s.lines_iter()` | core.md | Same name |
| `String` | `str::split` | `SAME-NAME` | `s.split(sep)` | `s.split(sep) / s.split_iter(sep)` | core.md | Same name |
| `String` | `str::split_whitespace` | `OTHER-NAME` | `s.split_whitespace()` | `s.split("")` | core.md | Hidden idiom: split("") |
| `String` | `str::split_once` | `MISSING-EASY` | `s.split_once(sep)` | `-` | yok | Very frequent in Rust; missing on Str! |
| `String` | `str::rsplit_once` | `MISSING-EASY` | `s.rsplit_once(sep)` | `-` | yok | Missing on Str! |
| `String` | `str::trim / trim_start / trim_end` | `SAME-NAME` | `s.trim_start()` | `s.trim() / trim_start() / trim_end()` | core.md | Exact match with Rust |
| `String` | `str::strip_prefix / strip_suffix` | `SAME-NAME` | `s.strip_prefix(p)` | `s.strip_prefix(p) / strip_suffix(p)` | core.md | Exact match with Rust |
| `String` | `str::contains / starts_with / ends_with` | `SAME-NAME` | `s.starts_with(p)` | `s.contains / starts_with / ends_with` | core.md | Exact match with Rust |
| `String` | `str::find` | `SAME-NAME` | `s.find(p)` | `s.find(p)` | core.md | Char index (Rust is byte index) |
| `String` | `str::rfind` | `MISSING-EASY` | `s.rfind(p)` | `-` | yok | Missing on Str |
| `String` | `str::replace / repeat` | `SAME-NAME` | `s.replace(a, b)` | `s.replace(a, b) / s.repeat(n)` | core.md | Exact match |
| `String` | `str::to_lowercase / to_uppercase` | `OTHER-NAME` | `s.to_lowercase()` | `s.lower() / s.upper()` | core.md | Shortened; ASCII only |
| `String` | `str::parse` | `OTHER-NAME` | `s.parse[Int]()` | `s.parse_int() / s.parse_float()` | core.md | Type-specific methods instead of generic parse[T] |
| `Option` | `Option::is_some / is_none` | `SAME-NAME` | `o.is_some()` | `o.is_some() / o.is_none()` | core.md | Exact match |
| `Option` | `Option::is_some_and / is_none_or` | `SAME-NAME` | `o.is_some_and(f)` | `o.is_some_and(f) / o.is_none_or(f)` | spec/topics | Exact match |
| `Option` | `Option::unwrap / expect` | `SAME-NAME` | `o.unwrap()` | `o.unwrap() / o.expect(msg)` | core.md | Exact match |
| `Option` | `Option::unwrap_or` | `SAME-NAME` | `o.unwrap_or(d)` | `o.unwrap_or(d)` | core.md | Exact match |
| `Option` | `Option::unwrap_or_else` | `SAME-NAME` | `o.unwrap_or_else(f)` | `o.unwrap_or_else(f)` | core.md | Exact match |
| `Option` | `Option::unwrap_or_default` | `SAME-NAME` | `o.unwrap_or_default()` | `o.unwrap_or_default()` | siqod.llms.md | Exact match |
| `Option` | `Option::map` | `SAME-NAME` | `o.map(f)` | `o.map(f)` | core.md | Exact match |
| `Option` | `Option::map_or / map_or_else` | `SAME-NAME` | `o.map_or(d, f)` | `o.map_or(d, f) / o.map_or_else(d, f)` | siqod.llms.md | Exact match |
| `Option` | `Option::and_then` | `SAME-NAME` | `o.and_then(f)` | `o.and_then(f)` | core.md | Exact match |
| `Option` | `Option::or_else` | `SAME-NAME` | `o.or_else(f)` | `o.or_else(f)` | core.md | Exact match |
| `Option` | `Option::filter` | `SAME-NAME` | `o.filter(f)` | `o.filter(f)` | core.md | Exact match |
| `Option` | `Option::ok_or / ok_or_else` | `SAME-NAME` | `o.ok_or(e)` | `o.ok_or(e) / o.ok_or_else(f)` | core.md | Exact match |
| `Option` | `Option::zip` | `SAME-NAME` | `a.zip(b)` | `a.zip(b)` | core.md | Exact match |
| `Option` | `Option::flatten` | `MISSING-EASY` | `o.flatten()` | `-` | yok | o.and_then(\|x\| x) |
| `Option` | `Option::or(other)` | `MISSING-EASY` | `a.or(b)` | `-` | yok | Only or_else(\|\| b) exists (note `or` is a keyword in Siqod!) |
| `Option` | `Option::take` | `MISSING-EASY` | `o.take()` | `-` | yok | Value semantics: copy + assign none |
| `Result` | `Result::is_ok / is_err` | `SAME-NAME` | `r.is_ok()` | `r.is_ok() / r.is_err()` | siqod.llms.md | Exact match |
| `Result` | `Result::is_ok_and / is_err_and` | `SAME-NAME` | `r.is_ok_and(f)` | `r.is_ok_and(f) / r.is_err_and(f)` | spec/topics | Exact match |
| `Result` | `Result::unwrap / expect` | `SAME-NAME` | `r.unwrap()` | `r.unwrap() / r.expect(msg)` | core.md | Exact match |
| `Result` | `Result::unwrap_err / expect_err` | `SAME-NAME` | `r.unwrap_err()` | `r.unwrap_err() / r.expect_err(msg)` | siqod.llms.md | Exact match |
| `Result` | `Result::unwrap_or` | `SAME-NAME` | `r.unwrap_or(d)` | `r.unwrap_or(d)` | core.md | Exact match |
| `Result` | `Result::unwrap_or_else` | `SAME-NAME` | `r.unwrap_or_else(f)` | `r.unwrap_or_else(f)` | core.md | Exact match |
| `Result` | `Result::unwrap_or_default` | `SAME-NAME` | `r.unwrap_or_default()` | `r.unwrap_or_default()` | siqod.llms.md | Exact match |
| `Result` | `Result::map` | `SAME-NAME` | `r.map(f)` | `r.map(f)` | core.md | Exact match |
| `Result` | `Result::map_err` | `SAME-NAME` | `r.map_err(f)` | `r.map_err(f)` | core.md | Exact match |
| `Result` | `Result::and_then` | `SAME-NAME` | `r.and_then(f)` | `r.and_then(f)` | core.md | Exact match |
| `Result` | `Result::or_else` | `SAME-NAME` | `r.or_else(f)` | `r.or_else(f)` | core.md | Exact match |
| `Result` | `Result::ok / err` | `SAME-NAME` | `r.ok() / r.err()` | `r.ok() / r.err()` | core.md | Exact match |
| `Result` | `Result::map_or / map_or_else` | `SAME-NAME` | `r.map_or(d, f)` | `r.map_or(d, f) / r.map_or_else(d, f)` | siqod.llms.md | Exact match |
| `HashMap` | `HashMap::new` | `OTHER-NAME` | `HashMap.new()` | `Map.new()` | core.md | Unified ordered Map |
| `HashMap` | `HashMap::len / is_empty` | `SAME-NAME` | `m.len()` | `m.len() / m.is_empty()` | core.md | Exact match |
| `HashMap` | `HashMap::insert` | `SAME-NAME` | `m.insert(k, v)` | `m.insert(k, v)` | core.md | Returns previous Opt[V] |
| `HashMap` | `HashMap::get` | `SAME-NAME` | `m.get(k)` | `m.get(k)` | core.md | Exact match |
| `HashMap` | `HashMap::contains_key` | `OTHER-NAME` | `m.contains_key(k)` | `m.contains(k)` | core.md | Shortened to contains(k) |
| `HashMap` | `HashMap::remove` | `SAME-NAME` | `m.remove(k)` | `m.remove(k)` | core.md | Returns Opt[V] |
| `HashMap` | `HashMap::keys / values` | `SAME-NAME` | `m.keys()` | `m.keys() / m.values()` | core.md | Exact match |
| `HashMap` | `HashMap::iter` | `OTHER-NAME` | `m.iter()` | `m.entries() / for (k, v) in m` | core.md | entries() or direct for (k, v) in m |
| `HashMap` | `HashMap::clear` | `MISSING-EASY` | `m.clear()` | `-` | yok | Missing on Map |
| `HashMap` | `HashMap::entry().or_insert()` | `OTHER-NAME` | `m.entry(k).or_insert(d)` | `m.edit(k, d, f) / m[k] += d` | siqod.llms.md | edit() or update_owned() |
| `BTreeMap` | `BTreeMap::range` | `SAME-NAME` | `m.range(lo, hi)` | `m.range(lo, hi)` | spec/topics | Half-open [lo, hi) on Map! |
| `BTreeMap` | `BTreeMap::first_key_value` | `OTHER-NAME` | `m.first_key_value()` | `m.entries_from / m.first_at_or_after` | spec/topics | Ordered cursor methods on Map |
| `BTreeMap` | `BTreeMap::last_key_value` | `OTHER-NAME` | `m.last_key_value()` | `m.last_at_or_before` | spec/topics | Ordered cursor methods on Map |
| `slice` | `slice::first / last` | `SAME-NAME` | `xs.first() / xs.last()` | `xs.first() / xs.last()` | core.md | Exact match |
| `slice` | `slice::get` | `SAME-NAME` | `xs.get(i)` | `xs.get(i)` | core.md | Exact match |
| `slice` | `slice::chunks` | `SAME-NAME` | `xs.chunks(n)` | `xs.chunks(n)` | core.md | Exact match |
| `slice` | `slice::windows` | `SAME-NAME` | `xs.windows(n)` | `xs.windows(n)` | spec/topics | Exact match |
| `slice` | `slice::starts_with / ends_with` | `MISSING-EASY` | `xs.starts_with(p)` | `-` | yok | Exists on Str, missing on List and Bytes |
| `slice` | `slice::swap` | `OTHER-NAME` | `xs.swap(i, j)` | `(xs[i], xs[j]) = (xs[j], xs[i])` | core.md | Tuple swap assignment |
| `slice` | `slice::rotate_left / rotate_right` | `MISSING-EASY` | `xs.rotate_left(k)` | `-` | yok | Exists on Int bits, missing on List |
| `slice` | `slice::fill` | `OTHER-NAME` | `xs.fill(v)` | `Buf.fill / Array.fill / [v] * n` | spec/topics | Array/Buf have fill(); List uses [v] * n |
| `slice` | `slice::split_at` | `MISSING-EASY` | `xs.split_at(i)` | `-` | yok | (xs[0..i], xs[i..xs.len()]) |
| `slice` | `slice::join` | `SAME-NAME` | `xs.join(sep)` | `xs.join(sep)` | core.md | List[Str] only |
| `slice` | `slice::concat` | `SAME-NAME` | `xs.concat()` | `xs.concat()` | siqod.llms.md | List[Str] only |
| `slice` | `slice::is_sorted` | `MISSING-EASY` | `xs.is_sorted()` | `-` | yok | Missing on List |

