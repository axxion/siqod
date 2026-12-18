<#
.SYNOPSIS
  Interactive SiqodOS launcher for Windows (QEMU for Windows + UEFI OVMF).
  Auto-detects WHPX hardware acceleration (`-accel whpx`) and falls back to TCG (`-accel tcg`).
  Opens a graphical QEMU window showing the 8x16 colored GOP framebuffer console with PS/2 keyboard
  input while keeping `-serial mon:stdio` in the PowerShell terminal.

.EXAMPLE
  .\os\tools\run_interactive.ps1 -QemuBin "C:\Program Files\qemu\qemu-system-x86_64.exe"
#>
param(
    [Parameter(Mandatory = $false)]
    [string]$QemuBin = "qemu-system-x86_64.exe",

    [Parameter(Mandatory = $false)]
    [string]$OvmfCode = "",

    [Parameter(Mandatory = $false)]
    [string]$OvmfVars = "",

    [Parameter(Mandatory = $false)]
    [string]$SiqBin = "",

    [Parameter(Mandatory = $false)]
    [string]$DiskImg = "",

    [switch]$ForceTcg
)

$ErrorActionPreference = "Stop"

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RepoRoot = (Resolve-Path (Join-Path $ScriptDir "..\..")).Path

if (-not $SiqBin) {
    $Candidate = Join-Path $RepoRoot "bin\siq.exe"
    if (Test-Path $Candidate) {
        $SiqBin = $Candidate
    } else {
        throw "siq.exe not found (pass -SiqBin <path>)"
    }
}

$QemuCmd = Get-Command $QemuBin -ErrorAction SilentlyContinue
if (-not $QemuCmd) {
    throw "QEMU binary not found: $QemuBin (pass -QemuBin <path-to-qemu-system-x86_64.exe>)"
}
$QemuPath = $QemuCmd.Source
$QemuDir = Split-Path -Parent $QemuPath

if (-not $OvmfCode) {
    foreach ($cand in @(
        (Join-Path $QemuDir "share\edk2-x86_64-code.fd"),
        (Join-Path $QemuDir "edk2-x86_64-code.fd")
    )) {
        if (Test-Path $cand) { $OvmfCode = $cand; break }
    }
}
if (-not $OvmfVars) {
    foreach ($cand in @(
        (Join-Path $QemuDir "share\edk2-i386-vars.fd"),
        (Join-Path $QemuDir "share\edk2-x86_64-vars.fd"),
        (Join-Path $QemuDir "edk2-i386-vars.fd")
    )) {
        if (Test-Path $cand) { $OvmfVars = $cand; break }
    }
}
if (-not $OvmfCode -or -not (Test-Path $OvmfCode)) {
    throw "OVMF code firmware not found (pass -OvmfCode <path-to-edk2-x86_64-code.fd>)"
}
if (-not $OvmfVars -or -not (Test-Path $OvmfVars)) {
    throw "OVMF vars firmware not found (pass -OvmfVars <path-to-edk2-vars.fd>)"
}

# Detect WHPX acceleration availability unless -ForceTcg is set
$Accel = "tcg"
if (-not $ForceTcg) {
    $AccelHelp = (& $QemuPath -accel help 2>&1) -join "`n"
    if ($AccelHelp -match "\bwhpx\b") {
        $Accel = "whpx"
    }
}
Write-Host "[0/3] QEMU: $QemuPath (accel=$Accel)"

$Tmp = Join-Path ([System.IO.Path]::GetTempPath()) ("siqodos_interactive_" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path (Join-Path $Tmp "esp\EFI\BOOT") | Out-Null

function Build-SqDirDisk {
    param([string]$OutPath, [hashtable[]]$Entries)
    $DiskBytes = New-Object byte[] (8192 * 512)
    $DirOff = 32 * 512
    $Magic = [System.Text.Encoding]::ASCII.GetBytes("SQDIR001")
    [Array]::Copy($Magic, 0, $DiskBytes, $DirOff, 8)
    $CntBytes = [BitConverter]::GetBytes([UInt32]$Entries.Count)
    [Array]::Copy($CntBytes, 0, $DiskBytes, $DirOff + 8, 4)

    $NextSec = 33
    for ($i = 0; $i -lt $Entries.Count; $i++) {
        $Name = $Entries[$i].Name
        $File = $Entries[$i].File
        $Data = [System.IO.File]::ReadAllBytes($File)
        $Nsecs = [int][Math]::Ceiling($Data.Length / 512.0)
        if ($NextSec + $Nsecs -gt 8192) {
            throw "Disk image full (> 8192 sectors)"
        }
        $EntOff = $DirOff + 32 + ($i * 32)
        $NameBytes = [System.Text.Encoding]::ASCII.GetBytes($Name)
        $CopyLen = [Math]::Min(16, $NameBytes.Length)
        [Array]::Copy($NameBytes, 0, $DiskBytes, $EntOff, $CopyLen)
        [Array]::Copy([BitConverter]::GetBytes([UInt32]$NextSec), 0, $DiskBytes, $EntOff + 16, 4)
        [Array]::Copy([BitConverter]::GetBytes([UInt32]$Data.Length), 0, $DiskBytes, $EntOff + 20, 4)
        [Array]::Copy($Data, 0, $DiskBytes, $NextSec * 512, $Data.Length)
        $NextSec += $Nsecs
    }
    [System.IO.File]::WriteAllBytes($OutPath, $DiskBytes)
    Write-Host "wrote $OutPath ($($Entries.Count) ELF programs, next free sector $NextSec)"
}

try {
    Write-Host "[1/3] Building 12 Ring 3 ELF64 programs and kernel EFI..."
    foreach ($prog in @("init", "shell", "ping", "dns", "tcp_cli", "sec_bad", "hello_user")) {
        & $SiqBin build (Join-Path $RepoRoot "os\user\$prog.sq") --target x86_64-none --base 0x8000400000 -o (Join-Path $Tmp "$prog.elf")
        if ($LASTEXITCODE -ne 0) { throw "Build failed for $prog" }
    }
    foreach ($tool in @("cat", "ls", "echo", "wc", "grep")) {
        & $SiqBin build (Join-Path $RepoRoot "os\user\coreutils\src\$tool.sq") --target x86_64-none --base 0x8000400000 -o (Join-Path $Tmp "$tool.elf")
        if ($LASTEXITCODE -ne 0) { throw "Build failed for coreutil $tool" }
    }
    & $SiqBin build (Join-Path $RepoRoot "os\kernel") --target uefi-x86_64 -o (Join-Path $Tmp "esp\EFI\BOOT\BOOTX64.EFI")
    if ($LASTEXITCODE -ne 0) { throw "Kernel build failed" }

    $DiskPath = if ($DiskImg) { $DiskImg } else { Join-Path $Tmp "disk.img" }
    if (-not $DiskImg -or -not (Test-Path $DiskImg)) {
        Write-Host "[2/3] Packing VirtIO-blk disk image ($DiskPath)..."
        Build-SqDirDisk -OutPath $DiskPath -Entries @(
            @{ Name = "init"; File = (Join-Path $Tmp "init.elf") },
            @{ Name = "shell"; File = (Join-Path $Tmp "shell.elf") },
            @{ Name = "ls"; File = (Join-Path $Tmp "ls.elf") },
            @{ Name = "cat"; File = (Join-Path $Tmp "cat.elf") },
            @{ Name = "echo"; File = (Join-Path $Tmp "echo.elf") },
            @{ Name = "wc"; File = (Join-Path $Tmp "wc.elf") },
            @{ Name = "grep"; File = (Join-Path $Tmp "grep.elf") },
            @{ Name = "ping"; File = (Join-Path $Tmp "ping.elf") },
            @{ Name = "dns"; File = (Join-Path $Tmp "dns.elf") },
            @{ Name = "tcp"; File = (Join-Path $Tmp "tcp_cli.elf") },
            @{ Name = "sec_bad"; File = (Join-Path $Tmp "sec_bad.elf") },
            @{ Name = "hello"; File = (Join-Path $Tmp "hello_user.elf") }
        )
    }

    $VarsCopy = Join-Path $Tmp "ovmf_vars.fd"
    Copy-Item $OvmfVars $VarsCopy -Force

    Write-Host "[3/3] Launching interactive QEMU ($Accel, graphical GOP window + -serial mon:stdio)..."
    $CpuFlag = if ($Accel -eq "whpx") { "max" } else { "qemu64,+smep,+smap" }
    $EspDir = (Join-Path $Tmp "esp") -replace "\\", "/"
    $DiskArg = $DiskPath -replace "\\", "/"
    $CodeArg = $OvmfCode -replace "\\", "/"
    $VarsArg = $VarsCopy -replace "\\", "/"

    & $QemuPath `
        -machine "q35,accel=$Accel" -cpu $CpuFlag -smp 4 -m 256 `
        -boot menu=off -vga std `
        -no-reboot `
        -drive "if=pflash,format=raw,readonly=on,file=$CodeArg" `
        -drive "if=pflash,format=raw,file=$VarsArg" `
        -drive "format=raw,file=fat:rw:$EspDir" `
        -drive "file=$DiskArg,format=raw,if=none,id=d0" `
        -device "virtio-blk-pci,drive=d0,disable-modern=on" `
        -netdev "user,id=n0" `
        -device "virtio-net-pci,netdev=n0,disable-modern=on,romfile=" `
        -device "isa-debug-exit,iobase=0xf4,iosize=0x04" `
        -serial "mon:stdio"
} finally {
    if (Test-Path $Tmp) {
        Remove-Item -Recurse -Force $Tmp -ErrorAction SilentlyContinue
    }
}
