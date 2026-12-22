# Build the Siqod compiler `siq.exe` from scratch on Windows (x86-64).
#
#   powershell -File bootstrap\bootstrap.ps1     the seed is the pinned seed executable for Windows, downloaded from
#                                                its GitHub release and checked against bootstrap\seeds.sha256;
#                                                without one (or offline) the frozen Rust compiler in
#                                                bootstrap\rust\, built with cargo
#   $env:SIQ_SEED = "path"; powershell -File bootstrap\bootstrap.ps1
#                                                the seed is that executable (looked up in bootstrap\seeds.sha256)
#   $env:SIQ_SEED = "rust"; powershell -File bootstrap\bootstrap.ps1
#                                                the seed is the frozen Rust compiler
#
# The seed compiles the compiler in selfhost\ (stage 1), stage 1 compiles it again (stage 2) and stage 2 once
# more (stage 3). Stage 2 and stage 3 must be the same bytes; the result is installed as bin\siq.exe (or in
# SIQ_INSTALL). When the sources have moved past what the seed can build, the seed first builds the commits that
# bootstrap\chain.sha256 names after its own (docs/verification.md, "The trust chain"), each with the compiler
# before it, and the last of them builds stage 1; that reads the commits from git, so it needs their history. A download goes through `gh release download` when GitHub's command line is there (it has the
# credentials a private repository needs), else straight from the release; SIQ_SEED_REPO names another
# repository than axxion/siqod. Nothing outside the repository is touched.
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$out = Join-Path $root "selfhost\target\bootstrap"
$install = if ($env:SIQ_INSTALL) { $env:SIQ_INSTALL } else { Join-Path $root "bin" }
$repo = if ($env:SIQ_SEED_REPO) { $env:SIQ_SEED_REPO } else { "axxion/siqod" }
$pins = Join-Path $root "bootstrap\seeds.sha256"
New-Item -ItemType Directory -Force $out | Out-Null
New-Item -ItemType Directory -Force $install | Out-Null

function Sha([string]$path) {
    (Get-FileHash -Algorithm SHA256 $path).Hash.ToLower()
}

# The frozen Rust compiler, built with cargo (the function's output is the path, so it reports on the host).
function RustSeed {
    $script:rustSeed = $true
    Write-Host "seed: the frozen Rust compiler (cargo build --release in bootstrap\rust\)"
    Push-Location (Join-Path $root "bootstrap\rust")
    $ErrorActionPreference = "Continue"
    cargo build --release --quiet 2>&1 | Out-Host
    $built = $LASTEXITCODE
    Pop-Location
    if ($built -ne 0) { throw "cargo build failed" }
    return (Join-Path $root "bootstrap\rust\target\release\siq.exe")
}

# Download the file $name of the release $tag as $to: whether it worked.
function Download([string]$name, [string]$tag, [string]$to) {
    Remove-Item -Force -ErrorAction SilentlyContinue $to
    if (Get-Command gh -ErrorAction SilentlyContinue) {
        $ErrorActionPreference = "Continue"
        & gh release download $tag --repo $repo --pattern $name --output $to 2>&1 | Out-Null
        if ($LASTEXITCODE -eq 0 -and (Test-Path $to)) { return $true }
        Remove-Item -Force -ErrorAction SilentlyContinue $to
    }
    try {
        $ProgressPreference = "SilentlyContinue"
        Invoke-WebRequest -UseBasicParsing -Uri "https://github.com/$repo/releases/download/$tag/$name" -OutFile $to
        return (Test-Path $to)
    } catch {
        Remove-Item -Force -ErrorAction SilentlyContinue $to
        return $false
    }
}

$rustSeed = $false
if ($env:SIQ_SEED -eq "rust") {
    $seed = RustSeed
} elseif ($env:SIQ_SEED) {
    $seed = (Resolve-Path $env:SIQ_SEED).Path
    $hash = Sha $seed
    $pinned = Get-Content $pins | Where-Object { $_.StartsWith("$hash ") }
    if ($pinned) {
        Write-Output "seed: $seed (pinned: $(($pinned.Substring($hash.Length + 1).Trim() -split '\s+') -join ' '))"
    } else {
        Write-Output "seed: $seed ($hash, not listed in bootstrap\seeds.sha256)"
    }
} else {
    $name = "siq-windows-x64.exe"
    $line = Get-Content $pins | Where-Object { -not $_.StartsWith("#") } | ForEach-Object { , ($_.Trim() -split '\s+') } | Where-Object { $_.Count -ge 3 -and $_[1] -eq $name } | Select-Object -Last 1
    if (-not $line) {
        Write-Output "no seed executable is pinned for this system in bootstrap\seeds.sha256"
        $seed = RustSeed
    } else {
        $want = $line[0]
        $tag = $line[2]
        $file = Join-Path $out "seed-$want.exe"
        if ((Test-Path $file) -and ((Sha $file) -eq $want)) {
            Write-Output "seed: $name of $tag (downloaded before, $want)"
            $seed = $file
        } elseif (Download $name $tag "$file.part") {
            $got = Sha "$file.part"
            if ($got -ne $want) {
                Remove-Item -Force "$file.part"
                throw "the downloaded $name of $tag has the SHA-256 $got, not $want as bootstrap\seeds.sha256 says"
            }
            Move-Item -Force "$file.part" $file
            Write-Output "seed: $name of $tag (downloaded, $want)"
            $seed = $file
        } else {
            Write-Output "could not download $name of $tag from $repo (offline, or no access to the repository)"
            $seed = RustSeed
        }
    }
}

# A stage: run the compiler, print its output only when it fails.
function Stage([string]$compiler, [string[]]$arguments) {
    # Warnings arrive on standard error, which Windows PowerShell would otherwise turn into a stopping error.
    $ErrorActionPreference = "Continue"
    $log = & $compiler @arguments 2>&1
    if ($LASTEXITCODE -ne 0) {
        $log | ForEach-Object { Write-Host "$_" }
        throw "$compiler failed"
    }
}

# The commits the chain builds after the compiler with the SHA-256 $hash (after the newest seed release when the
# chain does not list it): what a compiler has to build, one after the other, to reach the sources of today.
function Links([string]$hash) {
    $lines = @(Get-Content (Join-Path $root "bootstrap\chain.sha256") | Where-Object { $_.Trim() -ne "" -and -not $_.StartsWith("#") } |
        ForEach-Object { , ($_.Trim() -split '\s+') } | Where-Object { $_[1] -eq "siq-windows-x64.exe" })
    $at = -1
    $released = -1
    for ($i = 0; $i -lt $lines.Count; $i++) {
        if ($lines[$i][2] -eq $hash) { $at = $i }
        if ($lines[$i][3] -ne "-") { $released = $i }
    }
    if ($at -lt 0) { $at = $released }
    for ($i = $at + 1; $i -lt $lines.Count; $i++) { $lines[$i][0] }
}

# The seed refused the sources: build the links of the chain that follow it and give the last one's compiler.
function Bridge([string]$compiler) {
    $commits = @(Links (Sha $compiler))
    if ($commits.Count -eq 0) { return $null }
    # Windows' own tar (a tar of a Unix shell on the PATH reads `E:\...` as a host name).
    $tar = Join-Path $env:SystemRoot "System32\tar.exe"
    if (-not (Test-Path $tar)) { $tar = "tar" }
    foreach ($commit in $commits) {
        $short = $commit.Substring(0, 9)
        Write-Host "bridge: $short of bootstrap\chain.sha256"
        $dir = Join-Path $out "bridge-$short"
        Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $dir
        New-Item -ItemType Directory -Force $dir | Out-Null
        $archive = Join-Path $dir "tree.tar"
        $ErrorActionPreference = "Continue"
        & git -C $root -c core.autocrlf=false archive --format=tar -o $archive $commit selfhost 2>&1 | Out-Null
        if ($LASTEXITCODE -ne 0) {
            throw "git cannot read $commit, which the seed needs on the way to these sources: a shallow clone (git fetch --unshallow) or a source archive without history"
        }
        & $tar -xf $archive -C $dir
        if ($LASTEXITCODE -ne 0) { throw "tar could not unpack $archive" }
        $ErrorActionPreference = "Stop"
        $next = Join-Path $dir "siq.exe"
        Push-Location (Join-Path $dir "selfhost")
        try {
            Stage $compiler @("build", "-o", $next)
        } finally {
            Pop-Location
        }
        $compiler = $next
    }
    return $compiler
}

Push-Location (Join-Path $root "selfhost")
try {
    $ErrorActionPreference = "Continue"
    $log = & $seed build -o "$out\stage1.exe" 2>&1
    $code = $LASTEXITCODE
    $ErrorActionPreference = "Stop"
    if ($code -ne 0) {
        $last = $null
        if (-not $rustSeed) {
            Write-Output "the seed cannot build these sources: building the commits of bootstrap\chain.sha256 that follow it"
            $last = Bridge $seed
        }
        if (-not $last) {
            $log | ForEach-Object { Write-Output "$_" }
            if ($rustSeed) { Write-Output "the frozen Rust compiler cannot build these sources in one step: powershell -File bootstrap\verify-chain.ps1 -Tree does the whole chain" }
            throw "$seed failed"
        }
        Stage $last @("build", "-o", "$out\stage1.exe")
    }
    Stage "$out\stage1.exe" @("build", ".", "-o", "$out\stage2.exe")
    Stage "$out\stage2.exe" @("build", ".", "-o", "$out\stage3.exe")
} finally {
    Pop-Location
}
foreach ($n in 1, 2, 3) {
    Write-Output "stage ${n}: $(Sha "$out\stage$n.exe")"
}
if ((Sha "$out\stage2.exe") -ne (Sha "$out\stage3.exe")) {
    throw "stage 2 and stage 3 differ: the compiler does not reproduce itself"
}
if ((Sha "$out\stage1.exe") -eq (Sha "$out\stage2.exe")) {
    Write-Output "stage 1 = stage 2 = stage 3"
} else {
    Write-Output "stage 2 = stage 3 (stage 1 differs: the seed generates other code)"
}
Copy-Item -Force "$out\stage3.exe" (Join-Path $install "siq.exe")
Write-Output "installed $(Join-Path $install 'siq.exe')"
