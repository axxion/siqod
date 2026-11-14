# Build the Siqod compiler `siq.exe` from scratch on Windows.
#
#   powershell -File bootstrap\bootstrap.ps1     the seed is the Rust compiler in compiler\, built with cargo
#   $env:SIQ_SEED = "path"; powershell -File bootstrap\bootstrap.ps1
#                                                the seed is that executable (checked against bootstrap\seeds.sha256)
#
# The seed compiles the compiler in selfhost\ (stage 1), stage 1 compiles it again (stage 2) and stage 2 once
# more (stage 3). Stage 2 and stage 3 must be the same bytes; the result is installed as bin\siq.exe (or in
# SIQ_INSTALL). Nothing outside the repository is touched.
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$out = Join-Path $root "selfhost\target\bootstrap"
$install = if ($env:SIQ_INSTALL) { $env:SIQ_INSTALL } else { Join-Path $root "bin" }
New-Item -ItemType Directory -Force $out | Out-Null
New-Item -ItemType Directory -Force $install | Out-Null

function Sha([string]$path) {
    (Get-FileHash -Algorithm SHA256 $path).Hash.ToLower()
}

if ($env:SIQ_SEED) {
    $seed = $env:SIQ_SEED
    $hash = Sha $seed
    $pinned = Get-Content (Join-Path $root "bootstrap\seeds.sha256") | Where-Object { $_.StartsWith("$hash ") }
    if ($pinned) {
        Write-Output "seed: $seed (pinned: $($pinned.Substring($hash.Length + 1).Trim()))"
    } else {
        Write-Output "seed: $seed ($hash, not listed in bootstrap\seeds.sha256)"
    }
} else {
    Write-Output "seed: the Rust compiler (cargo build --release in compiler\)"
    Push-Location (Join-Path $root "compiler")
    cargo build --release --quiet
    $built = $LASTEXITCODE
    Pop-Location
    if ($built -ne 0) { throw "cargo build failed" }
    $seed = Join-Path $root "compiler\target\release\siq.exe"
}

# A stage: run the compiler, print its output only when it fails.
function Stage([string]$compiler, [string[]]$arguments) {
    # Warnings arrive on standard error, which Windows PowerShell would otherwise turn into a stopping error.
    $ErrorActionPreference = "Continue"
    $log = & $compiler @arguments 2>&1
    if ($LASTEXITCODE -ne 0) {
        $log | ForEach-Object { Write-Output "$_" }
        throw "$compiler failed"
    }
}

Push-Location (Join-Path $root "selfhost")
try {
    Stage $seed @("build", "-o", "$out\stage1.exe")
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
