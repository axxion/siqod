<#
 The measurable targets of docs/design.md section 14 (item 5.7), on Windows. Nothing is downloaded; everything is built in -Work and
 can be deleted afterwards. Needs: a `siq` (-Siq, default the one on PATH), `rustc` (skipped with a line when missing), PowerShell 5.1 or 7.

   powershell -File bench\targets\run.ps1 -Work E:\scratch\targets [-Siq PATH] [-Sections memory,compilermem,compile,size,startup]
                [-Runs 7] [-Div 1] [-Only nbody,fasta] [-UiApp DIR] [-SelfTree DIR] [-Cargo] [-Out results.md]

 Every number is the MINIMUM of -Runs runs (at least 7) of cases that run interleaved (A B C A B C ...), so that the load of a shared
 machine hits all alike. `var` is the difference between the minimum of the odd and of the even rounds in percent of the minimum:
 above 10 the minimum is not reproducible at this load (the row is marked `~` and the case is repeated once with twice the rounds).
 `cold` is the first run of a fresh file name (nothing of the build is cached by either compiler: what the first run adds is the
 operating system's file cache and the virus scanner); `warm` is the minimum of the rest.
 -UiApp is copied to -Work first (a package that uses std.ui); -SelfTree is the compiler source (default selfhost\ of this repository).
 -Cargo adds `cargo build` of the frozen Rust compiler (bootstrap\rust, 45k lines of Rust) in debug and release.
#>
param(
    [Parameter(Mandatory = $true)][string]$Work,
    [string]$Siq = "",
    [string]$Sections = "memory,compilermem,compile,size,startup",
    [int]$Runs = 7,
    [int]$Div = 1,
    [string]$Only = "",
    [string]$UiApp = "",
    [string]$SelfTree = "",
    [switch]$Cargo,
    [string]$Out = ""
)
$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "lib.ps1")
if ($Runs -lt 7) { throw "-Runs must be at least 7" }
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$aiw = Join-Path $repo "bench\ai-written"
if (-not $SelfTree) { $SelfTree = Join-Path $repo "selfhost" }
if (-not $Siq) { $Siq = (Get-Command siq -ErrorAction Stop).Source }
$haveRust = [bool](Get-Command rustc -ErrorAction SilentlyContinue)
# `rustc` on PATH is usually the rustup proxy, which starts the real compiler as a child: measure the real one (no download: `rustup which`)
$rustc = "rustc"
if ($haveRust -and (Get-Command rustup -ErrorAction SilentlyContinue)) { $w = (& rustup which rustc 2>$null | Select-Object -First 1); if ($w -and (Test-Path $w)) { $rustc = $w } }
New-Item -ItemType Directory -Force $Work | Out-Null
$want = @($Sections -split ',')
$onlyArr = @($Only -split ',' | Where-Object { $_ })
# name, size of the run, whether -Div applies (the same table as bench\ai-written\run.py)
$allPrograms = @(
    @("regex_redux", 10000000, $true), @("nbody", 19000000, $true), @("reverse_complement", 140000000, $true),
    @("spectral_norm", 4500, $true), @("k_nucleotide", 140000000, $true), @("pidigits", 36000, $true), @("fasta", 20000000, $true),
    @("fannkuch_redux", 10, $false), @("mandelbrot", 3000, $true), @("binary_trees", 16, $false)
)
$programs = @(); foreach ($p in $allPrograms) { if ($onlyArr.Count -eq 0 -or $onlyArr -contains $p[0]) { $programs += , $p } }
$lines = New-Object System.Collections.ArrayList
function Say([string]$s) { Write-Host $s; [void]$lines.Add($s) }
function Run-Quiet([string]$exe, [string]$a, [string]$cwd = "") { $r = Measure-Proc $exe $a $cwd; if ($r.Code -ne 0) { throw "failed: $exe $a" }; $r }
function Q([string]$p) { '"' + $p + '"' }
# Run a table of interleaved cases; repeat once with twice the rounds when a minimum varies more than 10 percent.
function Table-Cases($cases, [string]$field = "Ms") {
    $res = Measure-Cases $cases $Runs $field
    if (($res.Values | Where-Object { $_.Var -gt 10 }).Count -gt 0) {
        Say "(a minimum varied by more than 10 percent: repeating with $($Runs * 2) rounds)"
        $res = Measure-Cases $cases ($Runs * 2) $field
    }
    $res
}
function Mark($r) { if ($r.Var -gt 10) { "~" } else { "" } }

Say "## Run $(Get-Date -Format 'yyyy-MM-dd HH:mm')"
Say ""
Say "- siq: ``$(& $Siq --version | Select-Object -First 1)``; rustc: ``$(if ($haveRust) { (rustc --version) } else { 'none' })``; Go on this host: $(if (Get-Command go -ErrorAction SilentlyContinue) { 'yes' } else { 'no' }); runs per number: $Runs (minimum)"
Say "- repository commit: ``$(git -C $repo rev-parse --short HEAD 2>$null)``; siq sha256: ``$((Get-FileHash $Siq -Algorithm SHA256).Hash.Substring(0,12).ToLower())``"
Say "- load before: $(Get-Load)"
Say ""

# ---- build the programs once (not timed here; section compile times them) ----
$bin = Join-Path $Work "bin"; New-Item -ItemType Directory -Force $bin | Out-Null
function Build-All {
    foreach ($p in $programs) {
        $n = $p[0]
        $sq = Join-Path $bin "$n.sq.exe"; $rs = Join-Path $bin "$n.rs.exe"
        if (-not (Test-Path $sq)) { [void](Run-Quiet $Siq "build $(Q (Join-Path $aiw "$n.sq")) -o $(Q $sq)") }
        if ($haveRust -and -not (Test-Path $rs)) { [void](Run-Quiet $rustc "-O -o $(Q $rs) $(Q (Join-Path $aiw "$n.rs"))") }
    }
}
function Prog-Arg($p) { if ($p[2]) { [string][math]::Max(1, [int64]($p[1] / $Div)) } else { [string]$p[1] } }

if ($want -contains "memory") {
    Build-All
    Say "### Memory: peak working set (MiB) of the programs of bench/ai-written, size divided by $Div, minimum of $Runs interleaved runs"
    Say ""
    Say "| program | N | Siqod MiB | Rust MiB | Siqod / Rust | output | var % (S/R) |"
    Say "|---|---:|---:|---:|---:|---|---|"
    foreach ($p in $programs) {
        $n = $p[0]; $arg = Prog-Arg $p
        $sq = Join-Path $bin "$n.sq.exe"; $rs = Join-Path $bin "$n.rs.exe"
        $cases = [ordered]@{ siq = { Measure-Proc $sq $arg }.GetNewClosure() }
        if ($haveRust) { $cases["rust"] = { Measure-Proc $rs $arg }.GetNewClosure() }
        $t = Table-Cases $cases "MiB"
        $s = $t["siq"]; $r = $t["rust"]
        $ratio = if ($r) { (Fmt ($s.Min / $r.Min) 2) + "x" } else { "-" }
        $same = if ($r) { if ($s.Hash -eq $r.Hash) { "equal" } else { "DIFFERENT" } } else { "-" }
        Say ("| {0} | {1} | {2} | {3} | {4} | {5} | {6}{7} |" -f $n, $arg, (Fmt $s.Min), $(if ($r) { Fmt $r.Min } else { "-" }), $ratio, $same, (Fmt $s.Var 0), $(if ($r) { " / " + (Fmt $r.Var 0) } else { "" }))
    }
    Say ""
}
if ($want -contains "compilermem") {
    # the compiler's own memory
    $kv = Join-Path $repo "examples\kvstore"
    Say "### Memory of the compiler checking and building examples/kvstore (peak working set, MiB, minimum of $Runs runs; the peak of the compiler compiling itself is in the compile table)"
    Say ""
    Say "| what | peak MiB | wall ms | var % |"
    Say "|---|---:|---:|---:|"
    $selfOut = Join-Path $Work "self.exe"; $kvOut = Join-Path $Work "kv.exe"
    $cases = [ordered]@{
        "siq check examples/kvstore" = { Measure-Proc $Siq "check" $kv }.GetNewClosure()
        "siq build examples/kvstore" = { Measure-Proc $Siq "build -o $(Q $kvOut)" $kv }.GetNewClosure()
    }
    $t = Table-Cases $cases "MiB"
    foreach ($k in $t.Keys) { Say ("| {0} | {1}{2} | {3} | {4} |" -f $k, (Fmt $t[$k].Min), (Mark $t[$k]), (Fmt $t[$k].MinMs 0), (Fmt $t[$k].Var 0)) }
    Say ""
    Say "- load after: $(Get-Load)"
    Say ""
}

if ($want -contains "compile") {
    Say "### Compile time (ms), cold = first run, warm = minimum of the rest of $Runs interleaved runs, then peak MiB of the compiler process"
    Say ""
    Say "| program | siq check | siq build | rustc -O | rustc (debug) | Go | peak MiB siq build / rustc -O |"
    Say "|---|---|---|---|---|---|---|"
    $cdir = Join-Path $Work "c"; New-Item -ItemType Directory -Force $cdir | Out-Null
    $targets = @()
    foreach ($p in $programs) { $targets += , @($p[0], (Join-Path $aiw "$($p[0]).sq"), (Join-Path $aiw "$($p[0]).rs")) }
    $targets += , @("hello", (Join-Path $repo "examples\hello.sq"), (Join-Path $PSScriptRoot "hello.rs"))
    foreach ($t in $targets) {
        $n = $t[0]; $sqf = $t[1]; $rsf = $t[2]
        $o1 = Join-Path $cdir "$n.s.exe"; $o2 = Join-Path $cdir "$n.r.exe"; $o3 = Join-Path $cdir "$n.d.exe"
        $cases = [ordered]@{
            check = { Measure-Proc $Siq "check $(Q $sqf)" }.GetNewClosure()
            build = { Measure-Proc $Siq "build $(Q $sqf) -o $(Q $o1)" }.GetNewClosure()
        }
        if ($haveRust) {
            $cases["rustO"] = { Measure-Proc $rustc "-O -o $(Q $o2) $(Q $rsf)" }.GetNewClosure()
            $cases["rustD"] = { Measure-Proc $rustc "-o $(Q $o3) $(Q $rsf)" }.GetNewClosure()
        }
        $res = Table-Cases $cases "Ms"
        function Cell($r) { if (-not $r) { return "-" }; "{0} / {1}{2}" -f (Fmt $r.First 0), (Fmt $r.Min 0), (Mark $r) }
        Say ("| {0} | {1} | {2} | {3} | {4} | no Go here | {5} / {6} |" -f $n, (Cell $res["check"]), (Cell $res["build"]), (Cell $res["rustO"]), (Cell $res["rustD"]), (Fmt $res["build"].MinMiB 0), $(if ($haveRust) { Fmt $res["rustO"].MinMiB 0 } else { "-" }))
    }
    Say ""
    # a package that uses std.ui, and the compiler itself
    $big = [ordered]@{}
    if ($UiApp) {
        $ui = Join-Path $Work "uiapp"; if (Test-Path $ui) { Remove-Item -Recurse -Force $ui }
        New-Item -ItemType Directory $ui | Out-Null
        Copy-Item -Recurse -Force (Join-Path $UiApp "src") $ui; Copy-Item -Force (Join-Path $UiApp "siq.toml") $ui
        $uiOut = Join-Path $Work "ui.exe"
        $big["std.ui app: siq check"] = { Measure-Proc $Siq "check" $ui }.GetNewClosure()
        $big["std.ui app: siq build"] = { Measure-Proc $Siq "build -o $(Q $uiOut)" $ui }.GetNewClosure()
    }
    $selfOut = Join-Path $Work "self.exe"
    if ($onlyArr.Count -eq 0) {
    $big["compiler, siq check (whole package)"] = { Measure-Proc $Siq "check" $SelfTree }.GetNewClosure()
    $big["compiler, siq build (full self-build, stage 2)"] = { Measure-Proc $Siq "build -o $(Q $selfOut)" $SelfTree }.GetNewClosure()
    }
    $lc = (Get-ChildItem -Recurse -Filter *.sq $SelfTree | Where-Object { $_.FullName -notmatch '\\target\\' } | ForEach-Object { [IO.File]::ReadAllLines($_.FullName).Count } | Measure-Object -Sum).Sum
    Say "| larger packages | cold ms | warm ms | var % | peak MiB |"
    Say "|---|---:|---:|---:|---:|"
    $res = Table-Cases $big "Ms"
    foreach ($k in $res.Keys) { Say ("| {0} | {1} | {2}{3} | {4} | {5} |" -f $k, (Fmt $res[$k].First 0), (Fmt $res[$k].Min 0), (Mark $res[$k]), (Fmt $res[$k].Var 0), (Fmt $res[$k].MinMiB 0)) }
    Say ""
    Say "The compiler tree has $lc lines of Siqod (every line of every .sq file outside target\)."
    if ($Cargo -and $haveRust) {
        $rsdir = Join-Path $Work "rustc-src"; if (Test-Path $rsdir) { Remove-Item -Recurse -Force $rsdir }
        New-Item -ItemType Directory $rsdir | Out-Null
        Copy-Item -Recurse (Join-Path $repo "bootstrap\rust\src") $rsdir; Copy-Item (Join-Path $repo "bootstrap\rust\std") $rsdir -Recurse
        Copy-Item (Join-Path $repo "bootstrap\rust\Cargo.toml"), (Join-Path $repo "bootstrap\rust\Cargo.lock") $rsdir
        $tgt = Join-Path $Work "cargo-tgt"
        $env:CARGO_TARGET_DIR = $tgt
        $cc = [ordered]@{
            "cargo build (debug), 45k lines of Rust" = { if (Test-Path $tgt) { Remove-Item -Recurse -Force $tgt }; Measure-Proc "cargo" "build --quiet" $rsdir }.GetNewClosure()
        }
        $r1 = Measure-Cases $cc $Runs "Ms"
        $cc = [ordered]@{
            "cargo build --release (opt 3, lto, 1 codegen unit), 45k lines of Rust" = { if (Test-Path $tgt) { Remove-Item -Recurse -Force $tgt }; Measure-Proc "cargo" "build --release --quiet" $rsdir }.GetNewClosure()
        }
        $r2 = Measure-Cases $cc $Runs "Ms"
        Say ""
        Say "| the frozen Rust compiler, from scratch (nothing cached) | cold ms | min ms | var % |"
        Say "|---|---:|---:|---:|"
        foreach ($r in @($r1, $r2)) { foreach ($k in $r.Keys) { Say ("| {0} | {1} | {2}{3} | {4} |" -f $k, (Fmt $r[$k].First 0), (Fmt $r[$k].Min 0), (Mark $r[$k]), (Fmt $r[$k].Var 0)) } }
        Remove-Item Env:\CARGO_TARGET_DIR
    }
    Say ""
    Say "- load after: $(Get-Load)"
    Say ""
}

if ($want -contains "size") {
    Build-All
    Say "### Binary size (bytes; Windows x86-64; the Rust twins as ``rustc -O``, as ``-C opt-level=s -C strip=symbols``, and the smallest we can make: ``-C opt-level=s -C strip=symbols -C panic=abort -C lto=fat -C codegen-units=1``)"
    Say ""
    Say "| program | Siqod | Siqod wasm | rustc -O | rustc s+strip | rustc smallest | Siqod / rustc -O | Siqod / rustc s+strip |"
    Say "|---|---:|---:|---:|---:|---:|---:|---:|"
    $sz = Join-Path $Work "sz"; New-Item -ItemType Directory -Force $sz | Out-Null
    $items = @(); $items += , @("hello", (Join-Path $repo "examples\hello.sq"), (Join-Path $PSScriptRoot "hello.rs"))
    foreach ($p in $programs) { $items += , @($p[0], (Join-Path $aiw "$($p[0]).sq"), (Join-Path $aiw "$($p[0]).rs")) }
    foreach ($it in $items) {
        $n = $it[0]; $a = Join-Path $sz "$n.siq.exe"; $w = Join-Path $sz "$n.wasm"
        [void](Run-Quiet $Siq "build $(Q $it[1]) -o $(Q $a)")
        $ws = "-"; $r = Measure-Proc $Siq "build $(Q $it[1]) --target wasm -o $(Q $w)"; if ($r.Code -eq 0) { $ws = (Get-Item $w).Length }
        $r1 = "-"; $r2 = "-"; $r3 = "-"
        if ($haveRust) {
            $b1 = Join-Path $sz "$n.rO.exe"; $b2 = Join-Path $sz "$n.rS.exe"; $b3 = Join-Path $sz "$n.rM.exe"
            [void](Run-Quiet $rustc "-O -o $(Q $b1) $(Q $it[2])"); $r1 = (Get-Item $b1).Length
            [void](Run-Quiet $rustc "-C opt-level=s -C strip=symbols -o $(Q $b2) $(Q $it[2])"); $r2 = (Get-Item $b2).Length
            [void](Run-Quiet $rustc "-C opt-level=s -C strip=symbols -C panic=abort -C lto=fat -C codegen-units=1 -o $(Q $b3) $(Q $it[2])"); $r3 = (Get-Item $b3).Length
        }
        $sl = (Get-Item $a).Length
        Say ("| {0} | {1} | {2} | {3} | {4} | {5} | {6} | {7} |" -f $n, $sl, $ws, $r1, $r2, $r3, $(if ($haveRust) { (Fmt ($sl / $r1) 2) + "x" } else { "-" }), $(if ($haveRust) { (Fmt ($sl / $r2) 2) + "x" } else { "-" }))
    }
    if ($UiApp) {
        $ui = Join-Path $Work "uiapp"
        if (-not (Test-Path $ui)) { New-Item -ItemType Directory $ui | Out-Null; Copy-Item -Recurse -Force (Join-Path $UiApp "src") $ui; Copy-Item -Force (Join-Path $UiApp "siq.toml") $ui }
        $uo = Join-Path $sz "ui.exe"; [void](Run-Quiet $Siq "build -o $(Q $uo)" $ui)
        Say ("| std.ui app ({0}) | {1} | - | no Rust twin | - | - | - | - |" -f (Split-Path -Leaf $UiApp), (Get-Item $uo).Length)
    }
    Say ""
}

if ($want -contains "startup") {
    Build-All
    $sz = Join-Path $Work "sz"; New-Item -ItemType Directory -Force $sz | Out-Null
    $a = Join-Path $sz "hello.siq.exe"; $b = Join-Path $sz "hello.rO.exe"; $b2 = Join-Path $sz "hello.rM.exe"
    if (-not (Test-Path $a)) { [void](Run-Quiet $Siq "build $(Q (Join-Path $repo 'examples\hello.sq')) -o $(Q $a)") }
    if ($haveRust -and -not (Test-Path $b)) { [void](Run-Quiet $rustc "-O -o $(Q $b) $(Q (Join-Path $PSScriptRoot 'hello.rs'))") }
    if ($haveRust -and -not (Test-Path $b2)) { [void](Run-Quiet $rustc "-C opt-level=s -C strip=symbols -C panic=abort -C lto=fat -C codegen-units=1 -o $(Q $b2) $(Q (Join-Path $PSScriptRoot 'hello.rs'))") }
    $n = [math]::Max(20, $Runs)
    Say "### Startup: process start to exit of hello world (ms, $n interleaved runs, includes the operating system's process creation)"
    Say ""
    $cases = [ordered]@{ siq = { Measure-Proc $a "" }.GetNewClosure() }
    if ($haveRust) { $cases["rust -O"] = { Measure-Proc $b "" }.GetNewClosure(); $cases["rust smallest"] = { Measure-Proc $b2 "" }.GetNewClosure() }
    $res = Measure-Cases $cases $n "Ms"
    Say "| program | min | median | peak MiB (min of runs) |"
    Say "|---|---:|---:|---:|"
    $mm = Measure-Cases $cases $n "MiB"
    foreach ($k in $res.Keys) { Say ("| hello, {0} | {1} | {2} | {3} |" -f $k, (Fmt $res[$k].Min 2), (Fmt $res[$k].Median 2), (Fmt $mm[$k].Min 1)) }
    Say ""
}
Say "- load at the end: $(Get-Load)"
if ($Out) { [IO.File]::WriteAllText($Out, ($lines -join "`n") + "`n") }
