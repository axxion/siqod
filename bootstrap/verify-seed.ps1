# Check a set of seed executables (the assets of a `seed-*` release, or the ones a maintainer is about to publish) against
# the manifests and the source commit, with nothing but the files and this repository.
#
#   powershell -File bootstrap\verify-seed.ps1 -Dir DIR [-Commit COMMIT]
#
# DIR holds the assets under the names of the release (siq-windows-x64.exe, siq-linux-x64, siq-linux-arm64, siq-macos-arm64;
# any subset). For each file present:
#   1. its SHA-256 is looked up in bootstrap\seeds.sha256 (a published seed) and in bootstrap\chain.sha256 (the chain);
#      without -Commit a file must be listed in both, and both must name the same commit;
#      with -Commit (a release not published yet) the file must be in neither, or in both with that commit;
#   2. the commit is read from git: the tag of seeds.sha256, or -Commit; `git archive` of its selfhost\ is the source;
# then, with the Windows asset present (it runs here), the whole of it is rebuilt:
#   3. the Windows seed compiles selfhost\ of the commit and must write itself (a seed is stage 3 of its commit, so a
#      compiler built from it reproduces it: stage 4 = stage 3);
#   4. the same compiler writes every other asset present with `--target` and the bytes must equal the files.
# Exit status 0 only when every check passes. Nothing is downloaded or changed; the work happens in SIQ_CHAIN_DIR
# (default selfhost\target\chain). On another system use `bootstrap/verify-seed.sh` (the same with that system's asset).
param(
    [Parameter(Mandatory = $true)][string]$Dir,
    [string]$Commit = ""
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
# Windows' own tar (a tar of a Unix shell on the PATH reads `E:\...` as a host name).
$tar = Join-Path $env:SystemRoot "System32\tar.exe"
if (-not (Test-Path $tar)) { $tar = "tar" }
$work = if ($env:SIQ_CHAIN_DIR) { $env:SIQ_CHAIN_DIR } else { Join-Path $root "selfhost\target\chain" }
$names = @(
    @("siq-windows-x64.exe", "windows"),
    @("siq-linux-x64", "linux"),
    @("siq-linux-arm64", "linux-arm64"),
    @("siq-macos-arm64", "macos")
)
$failed = 0
function Bad([string]$m) { Write-Output "FAIL: $m"; $script:failed++ }
function Ok([string]$m) { Write-Output "ok:   $m" }
function Sha([string]$p) { (Get-FileHash -Algorithm SHA256 $p).Hash.ToLower() }

# A manifest as rows of fields; `#` lines are comments.
function Rows([string]$file) {
    Get-Content $file | Where-Object { -not $_.StartsWith("#") -and $_.Trim() -ne "" } | ForEach-Object { , ($_.Trim() -split '\s+') }
}
$pins = Rows (Join-Path $root "bootstrap\seeds.sha256")      # hash name tag
$chain = Rows (Join-Path $root "bootstrap\chain.sha256")     # commit name hash tag

$found = @{}
$commits = @{}
foreach ($n in $names) {
    $file = Join-Path $Dir $n[0]
    if (-not (Test-Path $file)) { continue }
    $h = Sha $file
    $found[$n[0]] = $file
    $pin = $pins | Where-Object { $_[0] -eq $h -and $_[1] -eq $n[0] } | Select-Object -First 1
    $link = $chain | Where-Object { $_[2] -eq $h -and $_[1] -eq $n[0] } | Select-Object -First 1
    if ($Commit -eq "") {
        if (-not $pin) { Bad "$($n[0]) ($h) is not pinned in bootstrap\seeds.sha256"; continue }
        if (-not $link) { Bad "$($n[0]) ($h) is not in bootstrap\chain.sha256"; continue }
        $tagCommit = (& git -C $root rev-parse "$($pin[2])^{commit}" 2>$null)
        if ($LASTEXITCODE -ne 0) { Bad "the tag $($pin[2]) is not in this repository (git fetch --tags)"; continue }
        if ($tagCommit.Trim() -ne $link[0]) { Bad "$($n[0]): the tag $($pin[2]) is $($tagCommit.Trim()), the chain says $($link[0])"; continue }
        $commits[$n[0]] = $link[0]
        Ok "$($n[0]) $h is pinned for $($pin[2]) and is link $($link[0].Substring(0, 9)) of the chain"
    } else {
        $full = (& git -C $root rev-parse "$Commit^{commit}").Trim()
        if ($pin -or $link) {
            if (-not ($link -and $link[0] -eq $full)) { Bad "$($n[0]) ($h) is listed, but not for $full"; continue }
            Ok "$($n[0]) $h is link $($full.Substring(0, 9)) of the chain"
        } else {
            Ok "$($n[0]) $h (not listed yet: a release being prepared for $($full.Substring(0, 9)))"
        }
        $commits[$n[0]] = $full
    }
}
if ($found.Count -eq 0) { Write-Output "no asset of a seed release in $Dir"; exit 2 }
if (($commits.Values | Select-Object -Unique).Count -gt 1) { Bad "the files belong to different commits: $(($commits.Values | Select-Object -Unique) -join ' ')" }

$host_asset = "siq-windows-x64.exe"
if ($failed -eq 0 -and $found.ContainsKey($host_asset)) {
    $c = $commits[$host_asset]
    $dir = Join-Path $work "verify-seed"
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $dir
    New-Item -ItemType Directory -Force $dir | Out-Null
    & git -C $root archive --format=tar -o (Join-Path $dir "tree.tar") $c selfhost
    & $tar -xf (Join-Path $dir "tree.tar") -C $dir
    $src = Join-Path $dir "selfhost"
    $seed = $found[$host_asset]
    $ErrorActionPreference = "Continue"
    Push-Location $src
    $out = Join-Path $dir "rebuilt.exe"
    & $seed build . -o $out 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) { Bad "the seed cannot build selfhost\ of $c" }
    elseif ((Sha $out) -eq (Sha $seed)) { Ok "the Windows seed compiles selfhost\ of $($c.Substring(0, 9)) into its own bytes" }
    else { Bad "the Windows seed compiles selfhost\ of $($c.Substring(0, 9)) into other bytes ($(Sha $out)), it is not stage 3 of that commit" }
    if (Test-Path $out) {
        foreach ($n in $names) {
            if ($n[0] -eq $host_asset -or -not $found.ContainsKey($n[0])) { continue }
            $o = Join-Path $dir $n[0]
            & $out build . -o $o --target $n[1] 2>&1 | Out-Null
            if ($LASTEXITCODE -ne 0) { Bad "cannot cross-build $($n[0])" }
            elseif ((Sha $o) -eq (Sha $found[$n[0]])) { Ok "$($n[0]) is what the compiler writes for --target $($n[1])" }
            else { Bad "$($n[0]) differs from what the compiler writes for --target $($n[1]) ($(Sha $o))" }
        }
    }
    Pop-Location
} elseif ($failed -eq 0) {
    Write-Output "note: the Windows asset is not in $Dir, so the files were checked against the manifests only (rebuild them on the system they are for with bootstrap/verify-seed.sh, or put the Windows asset next to them)"
}
if ($failed -gt 0) { Write-Output "$failed check(s) FAILED"; exit 1 }
Write-Output "all checks passed"
