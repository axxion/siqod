# Rebuild the chain of compilers from the frozen Rust compiler and compare every link with bootstrap\chain.sha256.
#
#   powershell -File bootstrap\verify-chain.ps1                 verify every link, Windows asset of each (stops at the first divergence)
#   powershell -File bootstrap\verify-chain.ps1 -AllTargets     also cross-build the other three assets of every link
#   powershell -File bootstrap\verify-chain.ps1 -Upto 2         only links 0 to 2
#   powershell -File bootstrap\verify-chain.ps1 -Tree           after the chain, build the working tree's selfhost\ with the last link
#   powershell -File bootstrap\verify-chain.ps1 -Add COMMIT     build COMMIT with the last link and print its lines for chain.sha256 (and seeds.sha256)
#                                                              (-FromRust: with the frozen Rust compiler; -Patch NAME: stage 1 from the tree with bootstrap\bridge\NAME)
#
# What it is (docs/verification.md, "The trust chain"): link 0 is the frozen Rust compiler (bootstrap\rust, built with cargo)
# compiling `selfhost\` of a commit it still understands; every later link is the compiler of the previous link compiling
# `selfhost\` of the next commit of the manifest. A link is three stages as in bootstrap.ps1: stage 1 (the previous link
# compiles the commit), stage 2 (stage 1 compiles it), stage 3 (stage 2 compiles it); stage 2 must equal stage 3 and stage 3 is
# the link, its SHA-256 must be the one recorded. The sources are read from git (`git archive COMMIT selfhost`), so the history
# must be there (a shallow clone cannot do it). No pinned seed executable is used: the pins in seeds.sha256 are only compared with
# what the chain makes. Nothing is downloaded; cargo is run offline (the Rust compiler has no dependencies).
#
# Environment: SIQ_CHAIN_DIR (the work directory, default selfhost\target\chain), CARGO_TARGET_DIR (where cargo builds).
param(
    [int]$Upto = -1,
    [switch]$AllTargets,
    [switch]$Tree,
    [string]$Add = "",
    [switch]$FromRust,
    [string]$Patch = "-"
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
# Windows' own tar (a tar of a Unix shell on the PATH reads `E:\...` as a host name).
$tar = Join-Path $env:SystemRoot "System32\tar.exe"
if (-not (Test-Path $tar)) { $tar = "tar" }
$manifest = Join-Path $root "bootstrap\chain.sha256"
$pins = Join-Path $root "bootstrap\seeds.sha256"
$work = if ($env:SIQ_CHAIN_DIR) { $env:SIQ_CHAIN_DIR } else { Join-Path $root "selfhost\target\chain" }
New-Item -ItemType Directory -Force $work | Out-Null

# The four assets: name, `--target` of the compiler.
$assets = @(
    @("siq-windows-x64.exe", "windows"),
    @("siq-linux-x64", "linux"),
    @("siq-linux-arm64", "linux-arm64"),
    @("siq-macos-arm64", "macos")
)
$host_asset = "siq-windows-x64.exe"

function Sha([string]$path) { (Get-FileHash -Algorithm SHA256 $path).Hash.ToLower() }

function Fail([string]$message) {
    Write-Output "DIVERGENCE: $message"
    exit 1
}

# Run a compiler in a directory; print its output only when it fails.
function Run([string]$dir, [string]$compiler, [string[]]$arguments) {
    $ErrorActionPreference = "Continue"
    Push-Location $dir
    $log = & $compiler @arguments 2>&1
    $code = $LASTEXITCODE
    Pop-Location
    if ($code -ne 0) {
        $log | Select-Object -First 40 | ForEach-Object { Write-Output "$_" }
        Fail "$compiler @arguments failed (status $code)"
    }
}

# The manifest: an ordered list of links, each (commit, tag, hashes by asset name).
$links = @()
foreach ($line in Get-Content $manifest) {
    if ($line.StartsWith("#") -or $line.Trim() -eq "") { continue }
    $f = $line.Trim() -split '\s+'
    if ($f.Count -lt 4) { throw "chain.sha256: cannot read the line: $line" }
    if ($links.Count -eq 0 -or $links[-1].commit -ne $f[0]) {
        $links += [pscustomobject]@{ commit = $f[0]; tag = $f[3]; from = $(if ($f.Count -gt 4) { $f[4] } else { "prev" }); patch = $(if ($f.Count -gt 5) { $f[5] } else { "-" }); hashes = @{} }
    }
    $links[-1].hashes[$f[1]] = $f[2]
}
if ($links.Count -eq 0) { throw "chain.sha256 has no links" }

# The tree of a commit: only `selfhost\`, which holds everything the compiler needs (the library is generated into it).
function Extract([string]$commit, [string]$to) {
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $to
    New-Item -ItemType Directory -Force $to | Out-Null
    $archive = Join-Path $to "tree.tar"
    & git -C $root archive --format=tar -o $archive $commit selfhost
    if ($LASTEXITCODE -ne 0) { Fail "git cannot read $commit (a shallow clone, or a commit that is not in this repository)" }
    & $tar -xf $archive -C $to
    Remove-Item -Force $archive
    return (Join-Path $to "selfhost")
}

# A link: `$seed` compiles the commit three times. Returns the path of stage 3 and writes the hashes of every asset asked for into $got.
function Link([string]$seed, [string]$commit, [string]$name, [bool]$cross, $got, [string]$patch = "-") {
    $dir = Join-Path $work $name
    $src = Extract $commit $dir
    $first = $src
    if ($patch -ne "-") {
        # Stage 1 is built from the tree with a bridge patch (bootstrap\bridge): the few lines that an older compiler refuses, and
        # that mean the same to the compiler of the commit. Stage 2 and 3 compile the commit as it is, so the result is the commit's own.
        $pdir = "$dir-patched"
        $first = Extract $commit $pdir
        & git -c core.autocrlf=false -c core.eol=lf apply --unsafe-paths -p1 "--directory=$pdir" (Join-Path $root "bootstrap\bridge\$patch")
        if ($LASTEXITCODE -ne 0) { Fail "$name ($commit): the bridge patch $patch does not apply" }
    }
    $s1 = Join-Path $dir "stage1.exe"
    $s2 = Join-Path $dir "stage2.exe"
    $s3 = Join-Path $dir "stage3.exe"
    Run $first $seed @("build", "-o", $s1)
    Run $src $s1 @("build", ".", "-o", $s2)
    Run $src $s2 @("build", ".", "-o", $s3)
    $h1 = Sha $s1; $h2 = Sha $s2; $h3 = Sha $s3
    Write-Host "    stage 1 $h1`n    stage 2 $h2`n    stage 3 $h3"
    if ($h2 -ne $h3) { Fail "$name ($commit): stage 2 and stage 3 differ, the compiler does not reproduce itself" }
    $got[$host_asset] = $h3
    if ($cross) {
        foreach ($a in $assets) {
            if ($a[0] -eq $host_asset) { continue }
            $out = Join-Path $dir $a[0]
            Run $src $s2 @("build", ".", "-o", $out, "--target", $a[1])
            $got[$a[0]] = Sha $out
        }
    }
    return $s3
}

# Link 0's compiler: the frozen Rust one.
function RustCompiler {
    Write-Host "link 0 is built by the frozen Rust compiler (cargo build --release in bootstrap\rust\)"
    Push-Location (Join-Path $root "bootstrap\rust")
    $ErrorActionPreference = "Continue"
    cargo build --release --quiet --offline 2>&1 | Out-Host
    $code = $LASTEXITCODE
    Pop-Location
    if ($code -ne 0) { throw "cargo build failed" }
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root "bootstrap\rust\target" }
    return (Join-Path $target "release\siq.exe")
}

# The seeds.sha256 lines of a tag, as asset -> hash.
function Pinned([string]$tag) {
    $r = @{}
    foreach ($line in Get-Content $pins) {
        if ($line.StartsWith("#")) { continue }
        $f = $line.Trim() -split '\s+'
        if ($f.Count -ge 3 -and $f[2] -eq $tag) { $r[$f[1]] = $f[0] }
    }
    return $r
}

if ($Add -ne "") {
    # What the maintainer runs for a new bridge or a new seed release: the last link of the chain must be at hand (verify first).
    $last = Join-Path $work ("link" + ($links.Count - 1))
    $seed = Join-Path $last "stage3.exe"
    if (-not (Test-Path $seed)) { throw "run verify-chain.ps1 first: $seed is the last link of the chain and is not built" }
    $commit = (& git -C $root rev-parse "$Add^{commit}").Trim()
    $got = @{}
    if ($FromRust) { $seed = RustCompiler }
    $null = Link $seed $commit "add" $true $got $Patch
    # The four files under the names of a release, ready to upload (nothing is uploaded here).
    $rel = Join-Path $work "add\release"
    New-Item -ItemType Directory -Force $rel | Out-Null
    foreach ($a in $assets) {
        $from = if ($a[0] -eq $host_asset) { Join-Path $work "add\stage3.exe" } else { Join-Path $work ("add\" + $a[0]) }
        Copy-Item -Force $from (Join-Path $rel $a[0])
    }
    Write-Output "release files: $rel (check them with bootstrap\verify-seed.ps1 -Dir that -Commit $commit)"
    Write-Output ""
    Write-Output "# lines for bootstrap\chain.sha256 (the last field: the seed tag, or - for a link that is no release):"
    $by = if ($FromRust) { "rust" } else { "prev" }
    foreach ($a in $assets) { Write-Output "$commit  $($a[0])  $($got[$a[0]])  -  $by  $Patch" }
    Write-Output "# lines for bootstrap\seeds.sha256 (TAG is seed-DATE-SHORTCOMMIT of the release):"
    foreach ($a in $assets) { Write-Output "$($got[$a[0]])  $($a[0])  TAG" }
    exit 0
}

$last = if ($Upto -ge 0) { [Math]::Min($Upto, $links.Count - 1) } else { $links.Count - 1 }
$rust = RustCompiler
$compiler = $null
$started = Get-Date
for ($k = 0; $k -le $last; $k++) {
    $l = $links[$k]
    Write-Output "link $k  $($l.commit.Substring(0, 9))  $(if ($l.tag -ne '-') { $l.tag } else { '(bridge, no release)' })  built by $(if ($l.from -eq 'rust') { 'the frozen Rust compiler' } else { 'link ' + ($k - 1) })$(if ($l.patch -ne '-') { ', stage 1 from the tree with ' + $l.patch })"
    $got = @{}
    $seed = if ($l.from -eq "rust") { $rust } else { $compiler }
    if (-not $seed) { Fail "link ${k}: chain.sha256 says it is built by the previous link, and there is none" }
    $stage3 = Link $seed $l.commit "link$k" $AllTargets.IsPresent $got $l.patch
    foreach ($asset in ($got.Keys | Sort-Object)) {
        $want = $l.hashes[$asset]
        if (-not $want) { Fail "link ${k}: chain.sha256 has no line for $asset" }
        if ($want -ne $got[$asset]) {
            Fail "link $k ($($l.commit)), $asset`n    recorded $want`n    rebuilt  $($got[$asset])`n  every link before it ($(if ($k -gt 0) { '0 to ' + ($k - 1) } else { 'none' })) matched"
        }
        Write-Output "    $asset  $want  matches"
    }
    if ($l.tag -ne "-") {
        # The pinned seed executables (seeds.sha256) are assets of the same commit: where one is pinned it must be the link.
        $pinned = Pinned $l.tag
        foreach ($asset in $got.Keys) {
            if ($pinned.ContainsKey($asset) -and $pinned[$asset] -ne $got[$asset]) {
                Fail "link $k ($($l.tag)), $asset`n    seeds.sha256 pins $($pinned[$asset])`n    the chain builds $($got[$asset])"
            }
        }
        Write-Output "    seeds.sha256 agrees ($($pinned.Count) assets pinned for $($l.tag))"
    }
    $compiler = $stage3
}
Write-Output "chain verified: links 0 to $last rebuilt from the frozen Rust compiler, every hash as recorded ($([int]((Get-Date) - $started).TotalSeconds) s)"

if ($Tree) {
    # The working tree's selfhost\ with the last link: the same three stages as bootstrap.ps1, so the result is what the tree builds today.
    $src = Join-Path $root "selfhost"
    $dir = Join-Path $work "tree"
    New-Item -ItemType Directory -Force $dir | Out-Null
    Run $src $compiler @("build", "-o", (Join-Path $dir "stage1.exe"))
    Run $src (Join-Path $dir "stage1.exe") @("build", ".", "-o", (Join-Path $dir "stage2.exe"))
    Run $src (Join-Path $dir "stage2.exe") @("build", ".", "-o", (Join-Path $dir "stage3.exe"))
    foreach ($n in 1, 2, 3) { Write-Output "tree stage ${n}: $(Sha (Join-Path $dir "stage$n.exe"))" }
    if ((Sha (Join-Path $dir "stage2.exe")) -ne (Sha (Join-Path $dir "stage3.exe"))) { Fail "the working tree: stage 2 and stage 3 differ" }
    Write-Output "the working tree builds from the chain, and its compiler reproduces itself"
}
