<#
.SYNOPSIS
  Build a safe, reproducible FAT32 UEFI ESP FILE image for SiqodOS real-PC bring-up (Windows).

.DESCRIPTION
  Compiles the SiqodOS UEFI x86-64 kernel (\EFI\BOOT\BOOTX64.EFI) and Ring 3 ELF64 userland
  programs (\SQDIR001\*.elf), then packs them into a deterministic 36 MiB GPT disk image file
  containing a single 33 MiB FAT32 ESP partition (label "SIQODOS ESP").

  Safety guarantees:
  - NEVER writes to physical devices or removable drives (\\.\*, \\?\*, PhysicalDrive*, \Device\*,
    and Removable drive letters are strictly rejected).
  - NEVER places \SQDIR001\XHCI.ON or \SQDIR001\STRICT.ON (nor legacy \SQDIR001\WRITE.OK) in the image
    (disk writes are governed by PartitionGate; xHCI remains READ-ONLY and network/SMP/sched soft-fail).
  - Outputs:
      <OutImg>               FAT32 ESP .img file
      <OutImg>.files.txt     Complete ESP file list with byte sizes and SHA-256 digests
      <OutImg>.sha256        SHA-256 digest of <OutImg>

.EXAMPLE
  .\os\tools\make_esp_image.ps1 -OutImg .\siqodos-esp.img

.EXAMPLE
  .\os\tools\make_esp_image.ps1 -OutImg .\build\siqodos-esp.img -StageDir .\build\esp_files
#>
param(
    [Parameter(Mandatory = $false)]
    [string]$OutImg = ".\siqodos-esp.img",

    [Parameter(Mandatory = $false)]
    [string]$StageDir = "",

    [Parameter(Mandatory = $false)]
    [string]$SiqBin = ""
)

$ErrorActionPreference = "Stop"

function Assert-SafeLocalPath {
    param(
        [string]$PathValue,
        [string]$Label,
        [switch]$RequireImgExtension
    )
    if ([string]::IsNullOrWhiteSpace($PathValue)) {
        throw "ERR: $Label path must not be empty."
    }
    if ($PathValue -match '^\\\\[\.\?]\\' -or
        $PathValue -match '^//[\.\?]/' -or
        $PathValue -match '(?i)PhysicalDrive' -or
        $PathValue -match '(?i)\\Device\\' -or
        $PathValue -match '(?i)GLOBALROOT' -or
        $PathValue -match '^[A-Za-z]:[\\/]?$') {
        throw "ERR: refusing to write $Label to raw device or bare drive root: $PathValue"
    }
    if ($RequireImgExtension -and ($PathValue -notmatch '(?i)\.img$')) {
        throw "ERR: $Label must end with .img (got: $PathValue)"
    }
    $Full = [System.IO.Path]::GetFullPath($PathValue)
    $Root = [System.IO.Path]::GetPathRoot($Full)
    if ($Root -match '^[A-Za-z]:\\$') {
        try {
            $Drive = New-Object System.IO.DriveInfo($Root)
            if ($Drive.DriveType -eq [System.IO.DriveType]::Removable) {
                throw "ERR: refusing to write $Label directly to removable drive $Root ($Full). Write to a local folder first, then copy files manually per os/HARDWARE_BRINGUP.md."
            }
        } catch [System.IO.IOException] {
            # Non-ready drive check ignored only if not removable
        }
    }
    return $Full
}

$OutImgFull = Assert-SafeLocalPath -PathValue $OutImg -Label "OutImg" -RequireImgExtension
$StageDirFull = ""
if ($StageDir) {
    $StageDirFull = Assert-SafeLocalPath -PathValue $StageDir -Label "StageDir"
}

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RepoRoot = (Resolve-Path (Join-Path $ScriptDir "..\..")).Path

if (-not $SiqBin) {
    $Candidate = Join-Path $RepoRoot "bin\siq.exe"
    if (Test-Path $Candidate) {
        $SiqBin = $Candidate
    } else {
        throw "ERR: siq.exe not found at $Candidate (pass -SiqBin <path>)"
    }
}
if (-not (Test-Path $SiqBin)) {
    throw "ERR: siq compiler not found: $SiqBin"
}

# IEEE 802.3 CRC32 (matches Python zlib.crc32)
[uint64]$CrcPoly = 3988292384 # 0xEDB88320
$CrcTable = New-Object uint32[] 256
for ($i = 0; $i -lt 256; $i++) {
    [uint64]$c = [uint64]$i
    for ($b = 0; $b -lt 8; $b++) {
        if (($c -band 1) -ne 0) {
            $c = $CrcPoly -bxor ($c -shr 1)
        } else {
            $c = $c -shr 1
        }
    }
    $CrcTable[$i] = [uint32]$c
}

function Get-Crc32 {
    param([byte[]]$Data, [int]$Length = -1)
    if ($Length -lt 0) { $Length = $Data.Length }
    [uint64]$crc = 4294967295 # 0xFFFFFFFF
    for ($i = 0; $i -lt $Length; $i++) {
        $idx = [int](($crc -bxor $Data[$i]) -band 0xFF)
        $crc = ([uint64]$CrcTable[$idx]) -bxor ($crc -shr 8)
    }
    return [uint32]($crc -bxor 4294967295)
}

function Get-Sha256Hex {
    param([byte[]]$Data)
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try {
        $hash = $sha.ComputeHash($Data)
        return ([System.BitConverter]::ToString($hash) -replace '-', '').ToLowerInvariant()
    } finally {
        $sha.Dispose()
    }
}

function Get-FileSha256Hex {
    param([string]$FilePath)
    $sha = [System.Security.Cryptography.SHA256]::Create()
    $fs = [System.IO.File]::OpenRead($FilePath)
    try {
        $hash = $sha.ComputeHash($fs)
        return ([System.BitConverter]::ToString($hash) -replace '-', '').ToLowerInvariant()
    } finally {
        $fs.Dispose()
        $sha.Dispose()
    }
}

function Test-Is83Name {
    param([string]$Name)
    $parts = $Name.Split('.')
    if ($parts.Length -gt 2) { return $false }
    $base = $parts[0]
    $ext = if ($parts.Length -eq 2) { $parts[1] } else { "" }
    if ($base.Length -lt 1 -or $base.Length -gt 8 -or $ext.Length -gt 3) { return $false }
    return ($base -cmatch '^[A-Za-z0-9_\$~!#%&\-{}()@\^`]+$') -and ($ext -cmatch '^[A-Za-z0-9_\$~!#%&\-{}()@\^`]*$')
}

function New-ShortName11 {
    param([string]$Name, [System.Collections.Generic.HashSet[string]]$UsedShorts)
    if (Test-Is83Name $Name) {
        $parts = $Name.ToUpperInvariant().Split('.')
        $base = $parts[0].PadRight(8, ' ')
        $extPart = if ($parts.Length -eq 2) { $parts[1] } else { "" }
        $ext = $extPart.PadRight(3, ' ')
        $cand = $base + $ext
        if ($UsedShorts.Add($cand)) {
            return [System.Text.Encoding]::ASCII.GetBytes($cand)
        }
    }
    $dotIdx = $Name.LastIndexOf('.')
    $rawBase = if ($dotIdx -ge 0) { $Name.Substring(0, $dotIdx) } else { $Name }
    $rawExt = if ($dotIdx -ge 0) { $Name.Substring($dotIdx + 1) } else { "" }
    $cleanBase = ($rawBase.ToUpperInvariant() -creplace '[^A-Z0-9_]', '')
    $cleanExt = ($rawExt.ToUpperInvariant() -creplace '[^A-Z0-9]', '')
    if ($cleanExt.Length -gt 3) { $cleanExt = $cleanExt.Substring(0, 3) }
    for ($n = 1; $n -lt 100; $n++) {
        $suffix = "~$n"
        $maxBase = 8 - $suffix.Length
        $prefix = if ($cleanBase.Length -gt $maxBase) { $cleanBase.Substring(0, $maxBase) } else { $cleanBase }
        $cand = ($prefix + $suffix).PadRight(8, ' ') + $cleanExt.PadRight(3, ' ')
        if ($UsedShorts.Add($cand)) {
            return [System.Text.Encoding]::ASCII.GetBytes($cand)
        }
    }
    throw "ERR: cannot generate 8.3 short name for $Name"
}

function Get-LfnChecksum {
    param([byte[]]$Short11)
    [int]$chk = 0
    for ($i = 0; $i -lt 11; $i++) {
        $chk = (((($chk -band 1) -shl 7) + ($chk -shr 1) + $Short11[$i]) -band 0xFF)
    }
    return [byte]$chk
}

function New-LfnEntries {
    param([string]$LongName, [byte[]]$Short11)
    $chk = Get-LfnChecksum $Short11
    $units = New-Object System.Collections.Generic.List[uint16]
    foreach ($ch in $LongName.ToCharArray()) {
        $units.Add([uint16][char]$ch)
    }
    if (($units.Count % 13) -ne 0) {
        $units.Add([uint16]0x0000)
        while (($units.Count % 13) -ne 0) {
            $units.Add([uint16]0xFFFF)
        }
    }
    $totalChunks = [int]($units.Count / 13)
    $ms = New-Object System.IO.MemoryStream
    for ($idx = $totalChunks - 1; $idx -ge 0; $idx--) {
        $e = New-Object byte[] 32
        [byte]$seq = [byte]($idx + 1)
        if ($idx -eq ($totalChunks - 1)) { $seq = [byte]($seq -bor 0x40) }
        $e[0] = $seq
        $base = $idx * 13
        for ($j = 0; $j -lt 5; $j++) {
            [Array]::Copy([BitConverter]::GetBytes($units[$base + $j]), 0, $e, 1 + ($j * 2), 2)
        }
        $e[11] = 0x0F
        $e[12] = 0x00
        $e[13] = $chk
        for ($j = 0; $j -lt 6; $j++) {
            [Array]::Copy([BitConverter]::GetBytes($units[$base + 5 + $j]), 0, $e, 14 + ($j * 2), 2)
        }
        $e[26] = 0x00; $e[27] = 0x00
        for ($j = 0; $j -lt 2; $j++) {
            [Array]::Copy([BitConverter]::GetBytes($units[$base + 11 + $j]), 0, $e, 28 + ($j * 2), 2)
        }
        $ms.Write($e, 0, 32)
    }
    return $ms.ToArray()
}

function New-DirEnt {
    param([byte[]]$Name11, [byte]$Attr, [uint32]$Clus, [uint32]$Size)
    $e = New-Object byte[] 32
    [Array]::Copy($Name11, 0, $e, 0, 11)
    $e[11] = $Attr
    [Array]::Copy([BitConverter]::GetBytes([uint16](($Clus -shr 16) -band 0xFFFF)), 0, $e, 20, 2)
    [Array]::Copy([BitConverter]::GetBytes([uint16]($Clus -band 0xFFFF)), 0, $e, 26, 2)
    [Array]::Copy([BitConverter]::GetBytes([uint32]$Size), 0, $e, 28, 4)
    return $e
}

function Write-U16LE { param([byte[]]$Buf, [int]$Off, [uint16]$Val) [Array]::Copy([BitConverter]::GetBytes($Val), 0, $Buf, $Off, 2) }
function Write-U32LE { param([byte[]]$Buf, [int]$Off, [uint32]$Val) [Array]::Copy([BitConverter]::GetBytes($Val), 0, $Buf, $Off, 4) }
function Write-U64LE { param([byte[]]$Buf, [int]$Off, [uint64]$Val) [Array]::Copy([BitConverter]::GetBytes($Val), 0, $Buf, $Off, 8) }

$Tmp = Join-Path ([System.IO.Path]::GetTempPath()) ("siqodos_esp_" + [System.Guid]::NewGuid().ToString("N"))
$ElfDir = Join-Path $Tmp "elfs"
New-Item -ItemType Directory -Force -Path $ElfDir | Out-Null

try {
    $BaseAddr = "0x8000400000"
    Write-Host "[1/3] Building SiqodOS UEFI kernel and Ring 3 ELF64 programs..."

    $BootEfiPath = Join-Path $Tmp "BOOTX64.EFI"
    & $SiqBin build (Join-Path $RepoRoot "os\kernel") --target uefi-x86_64 -o $BootEfiPath
    if ($LASTEXITCODE -ne 0) { throw "ERR: kernel build failed (exit $LASTEXITCODE)" }

    $BuildSpecs = @(
        @{ Out = "init.elf";        Src = "os\user\init_sup" },
        @{ Out = "shell.elf";       Src = "os\user\shell.sq" },
        @{ Out = "ls.elf";          Src = "os\user\coreutils\src\ls.sq" },
        @{ Out = "cat.elf";         Src = "os\user\coreutils\src\cat.sq" },
        @{ Out = "echo.elf";        Src = "os\user\coreutils\src\echo.sq" },
        @{ Out = "wc.elf";          Src = "os\user\coreutils\src\wc.sq" },
        @{ Out = "grep.elf";        Src = "os\user\coreutils\src\grep.sq" },
        @{ Out = "ping.elf";        Src = "os\user\ping.sq" },
        @{ Out = "dns.elf";         Src = "os\user\dns.sq" },
        @{ Out = "tcp.elf";         Src = "os\user\tcp_cli.sq" },
        @{ Out = "sec_bad.elf";     Src = "os\user\sec_bad.sq" },
        @{ Out = "hello.elf";       Src = "os\user\hello_user.sq" },
        @{ Out = "sec_nocap.elf";   Src = "os\user\sec_nocap.sq" },
        @{ Out = "sec_ro.elf";      Src = "os\user\sec_ro.sq" },
        @{ Out = "ui_demo.elf";     Src = "os\user\ui_demo.sq" },
        @{ Out = "display_srv.elf"; Src = "os\user\display_srv.sq" },
        @{ Out = "win_client.elf";  Src = "os\user\win_client.sq" },
        @{ Out = "desktop_srv.elf"; Src = "os\user\ui_desk.sq" },
        @{ Out = "desktop_cli.elf"; Src = "os\user\ui_notepad" }
    )

    $ForbiddenFlags = @("WRITE.OK", "XHCI.ON", "STRICT.ON")
    $ElfItems = New-Object System.Collections.Generic.List[hashtable]
    foreach ($spec in $BuildSpecs) {
        if ($ForbiddenFlags -contains $spec.Out.ToUpperInvariant()) {
            throw "ERR: forbidden opt-in flag in ESP list: $($spec.Out)"
        }
        $outFile = Join-Path $ElfDir $spec.Out
        $srcPath = Join-Path $RepoRoot $spec.Src
        & $SiqBin build $srcPath --target x86_64-none --base $BaseAddr -o $outFile
        if ($LASTEXITCODE -ne 0) { throw "ERR: build failed for $($spec.Out) (exit $LASTEXITCODE)" }
        $ElfItems.Add(@{ Name = $spec.Out; Data = [System.IO.File]::ReadAllBytes($outFile); Path = $outFile })
    }

    $EfiBytes = [System.IO.File]::ReadAllBytes($BootEfiPath)

    Write-Host "[2/3] Packing deterministic FAT32 ESP file image: $OutImgFull ..."

    $SECTOR = 512
    $TOTAL_SECTORS = 73728  # 36 MiB GPT disk (ESP only)
    $ESP_START = 2048
    $ESP_SECTORS = 67584    # 33 MiB FAT32 (>65525 clusters at 1 sector/cluster)
    $ESP_END = $ESP_START + $ESP_SECTORS - 1

    # Build FAT32 ESP partition image
    $EspImg = New-Object byte[] ($ESP_SECTORS * $SECTOR)
    $Reserved = 32
    $NumFats = 2
    $FatSz = 520
    $DataSec0 = $Reserved + ($NumFats * $FatSz)
    $TotalClusters = $ESP_SECTORS - $DataSec0
    if ($TotalClusters -lt 65525) { throw "ERR: FAT32 requires >= 65525 clusters" }

    $Bpb = New-Object byte[] $SECTOR
    $Bpb[0] = 0xEB; $Bpb[1] = 0x58; $Bpb[2] = 0x90
    [Array]::Copy([System.Text.Encoding]::ASCII.GetBytes("SIQODOS "), 0, $Bpb, 3, 8)
    Write-U16LE $Bpb 11 ([uint16]$SECTOR)
    $Bpb[13] = 1
    Write-U16LE $Bpb 14 ([uint16]$Reserved)
    $Bpb[16] = [byte]$NumFats
    Write-U16LE $Bpb 17 0
    Write-U16LE $Bpb 19 0
    $Bpb[21] = 0xF8
    Write-U16LE $Bpb 22 0
    Write-U16LE $Bpb 24 63
    Write-U16LE $Bpb 26 255
    Write-U32LE $Bpb 28 ([uint32]$ESP_START)
    Write-U32LE $Bpb 32 ([uint32]$ESP_SECTORS)
    Write-U32LE $Bpb 36 ([uint32]$FatSz)
    Write-U16LE $Bpb 40 0
    Write-U16LE $Bpb 42 0
    Write-U32LE $Bpb 44 2
    Write-U16LE $Bpb 48 1
    Write-U16LE $Bpb 50 6
    $Bpb[64] = 0x80
    $Bpb[66] = 0x29
    Write-U32LE $Bpb 67 ([uint32]0x51C0D013)
    [Array]::Copy([System.Text.Encoding]::ASCII.GetBytes("SIQODOS ESP"), 0, $Bpb, 71, 11)
    [Array]::Copy([System.Text.Encoding]::ASCII.GetBytes("FAT32   "), 0, $Bpb, 82, 8)
    $Bpb[510] = 0x55; $Bpb[511] = 0xAA
    [Array]::Copy($Bpb, 0, $EspImg, 0, $SECTOR)
    [Array]::Copy($Bpb, 0, $EspImg, 6 * $SECTOR, $SECTOR)

    $Fsi = New-Object byte[] $SECTOR
    Write-U32LE $Fsi 0 ([uint32]0x41615252)
    Write-U32LE $Fsi 484 ([uint32]0x61417272)
    Write-U32LE $Fsi 488 ([uint32]::MaxValue)
    Write-U32LE $Fsi 492 ([uint32]::MaxValue)
    $Fsi[510] = 0x55; $Fsi[511] = 0xAA
    [Array]::Copy($Fsi, 0, $EspImg, 1 * $SECTOR, $SECTOR)

    $Fat = New-Object byte[] ($FatSz * $SECTOR)
    function Set-FatEntry { param([uint32]$Clus, [uint32]$Val) Write-U32LE $Fat ([int]($Clus * 4)) $Val }
    function Get-ClusOff { param([uint32]$Clus) return [int](($DataSec0 + ($Clus - 2)) * $SECTOR) }

    Set-FatEntry 0 0x0FFFFFF8
    Set-FatEntry 1 0x0FFFFFFF
    Set-FatEntry 2 0x0FFFFFFF  # /
    Set-FatEntry 3 0x0FFFFFFF  # /EFI
    Set-FatEntry 4 0x0FFFFFFF  # /EFI/BOOT

    $UsedShorts = New-Object 'System.Collections.Generic.HashSet[string]'
    $SqPlan = New-Object System.Collections.Generic.List[hashtable]
    $SqDirBytesLen = 64  # "." and ".."
    foreach ($item in $ElfItems) {
        $short11 = New-ShortName11 -Name $item.Name -UsedShorts $UsedShorts
        $lfn = if (Test-Is83Name $item.Name) { New-Object byte[] 0 } else { New-LfnEntries -LongName $item.Name -Short11 $short11 }
        $SqPlan.Add(@{ Name = $item.Name; Data = $item.Data; Short11 = $short11; Lfn = $lfn })
        $SqDirBytesLen += $lfn.Length + 32
    }

    $SqDirClusCount = [Math]::Max(1, [int][Math]::Ceiling($SqDirBytesLen / [double]$SECTOR))
    for ($i = 0; $i -lt $SqDirClusCount; $i++) {
        [uint32]$c = [uint32](5 + $i)
        [uint32]$nextVal = if ($i + 1 -eq $SqDirClusCount) { 0x0FFFFFFF } else { $c + 1 }
        Set-FatEntry $c $nextVal
    }

    $script:NextClus = [uint32](5 + $SqDirClusCount)
    function Alloc-Blob {
        param([byte[]]$Payload)
        [uint32]$start = $script:NextClus
        [uint32]$nclus = [uint32][Math]::Max(1, [int][Math]::Ceiling($Payload.Length / [double]$SECTOR))
        if (($start + $nclus) -ge ($TotalClusters + 2)) {
            throw "ERR: FAT32 ESP image out of space"
        }
        for ($idx = 0; $idx -lt $nclus; $idx++) {
            [uint32]$c = [uint32]($start + $idx)
            [uint32]$nextVal = if ($idx + 1 -eq $nclus) { 0x0FFFFFFF } else { $c + 1 }
            Set-FatEntry $c $nextVal
        }
        $off = Get-ClusOff $start
        [Array]::Copy($Payload, 0, $EspImg, $off, $Payload.Length)
        $script:NextClus = [uint32]($start + $nclus)
        return $start
    }

    $EfiStart = Alloc-Blob $EfiBytes

    # Cluster 2: Root directory
    $RootMs = New-Object System.IO.MemoryStream
    $e1 = New-DirEnt ([System.Text.Encoding]::ASCII.GetBytes("EFI        ")) 0x10 3 0
    $e2 = New-DirEnt ([System.Text.Encoding]::ASCII.GetBytes("SQDIR001   ")) 0x10 5 0
    $RootMs.Write($e1, 0, 32); $RootMs.Write($e2, 0, 32)
    $RootBytes = $RootMs.ToArray()
    [Array]::Copy($RootBytes, 0, $EspImg, (Get-ClusOff 2), $RootBytes.Length)

    # Cluster 3: /EFI
    $EfiDirMs = New-Object System.IO.MemoryStream
    $d1 = New-DirEnt ([System.Text.Encoding]::ASCII.GetBytes(".          ")) 0x10 3 0
    $d2 = New-DirEnt ([System.Text.Encoding]::ASCII.GetBytes("..         ")) 0x10 0 0
    $d3 = New-DirEnt ([System.Text.Encoding]::ASCII.GetBytes("BOOT       ")) 0x10 4 0
    $EfiDirMs.Write($d1, 0, 32); $EfiDirMs.Write($d2, 0, 32); $EfiDirMs.Write($d3, 0, 32)
    $EfiDirBytes = $EfiDirMs.ToArray()
    [Array]::Copy($EfiDirBytes, 0, $EspImg, (Get-ClusOff 3), $EfiDirBytes.Length)

    # Cluster 4: /EFI/BOOT
    $BootDirMs = New-Object System.IO.MemoryStream
    $b1 = New-DirEnt ([System.Text.Encoding]::ASCII.GetBytes(".          ")) 0x10 4 0
    $b2 = New-DirEnt ([System.Text.Encoding]::ASCII.GetBytes("..         ")) 0x10 3 0
    $b3 = New-DirEnt ([System.Text.Encoding]::ASCII.GetBytes("BOOTX64 EFI")) 0x20 $EfiStart ([uint32]$EfiBytes.Length)
    $BootDirMs.Write($b1, 0, 32); $BootDirMs.Write($b2, 0, 32); $BootDirMs.Write($b3, 0, 32)
    $BootDirBytes = $BootDirMs.ToArray()
    [Array]::Copy($BootDirBytes, 0, $EspImg, (Get-ClusOff 4), $BootDirBytes.Length)

    # Clusters 5..(5+SqDirClusCount-1): /SQDIR001
    $SqDirMs = New-Object System.IO.MemoryStream
    $s1 = New-DirEnt ([System.Text.Encoding]::ASCII.GetBytes(".          ")) 0x10 5 0
    $s2 = New-DirEnt ([System.Text.Encoding]::ASCII.GetBytes("..         ")) 0x10 0 0
    $SqDirMs.Write($s1, 0, 32); $SqDirMs.Write($s2, 0, 32)
    foreach ($p in $SqPlan) {
        $st = Alloc-Blob $p.Data
        if ($p.Lfn.Length -gt 0) {
            $SqDirMs.Write($p.Lfn, 0, $p.Lfn.Length)
        }
        $de = New-DirEnt $p.Short11 0x20 $st ([uint32]$p.Data.Length)
        $SqDirMs.Write($de, 0, 32)
    }
    $SqDirBytes = $SqDirMs.ToArray()
    [Array]::Copy($SqDirBytes, 0, $EspImg, (Get-ClusOff 5), $SqDirBytes.Length)

    for ($fi = 0; $fi -lt $NumFats; $fi++) {
        $off = ($Reserved + ($fi * $FatSz)) * $SECTOR
        [Array]::Copy($Fat, 0, $EspImg, $off, $Fat.Length)
    }

    # Build GPT structures (deterministic UUIDs matching make_esp_image.sh)
    $DiskGuid = ([Guid]"510d0513-0000-4000-8000-000000000001").ToByteArray()
    $EspType  = ([Guid]"C12A7328-F81F-11D2-BA4B-00A0C93EC93B").ToByteArray()
    $EspGuid  = ([Guid]"510d0513-0000-4000-8000-000000000002").ToByteArray()

    $Entries = New-Object byte[] (128 * 128)
    [Array]::Copy($EspType, 0, $Entries, 0, 16)
    [Array]::Copy($EspGuid, 0, $Entries, 16, 16)
    Write-U64LE $Entries 32 ([uint64]$ESP_START)
    Write-U64LE $Entries 40 ([uint64]$ESP_END)
    Write-U64LE $Entries 48 0
    $PartNameBytes = [System.Text.Encoding]::Unicode.GetBytes("SiqodOS ESP")
    [Array]::Copy($PartNameBytes, 0, $Entries, 56, [Math]::Min(72, $PartNameBytes.Length))
    $EntriesCrc = Get-Crc32 $Entries

    function New-GptHeader {
        param([uint64]$MyLba, [uint64]$AltLba, [uint64]$EntryLba)
        $hdr = New-Object byte[] $SECTOR
        [Array]::Copy([System.Text.Encoding]::ASCII.GetBytes("EFI PART"), 0, $hdr, 0, 8)
        Write-U32LE $hdr 8 0x00010000
        Write-U32LE $hdr 12 92
        Write-U32LE $hdr 16 0
        Write-U32LE $hdr 20 0
        Write-U64LE $hdr 24 $MyLba
        Write-U64LE $hdr 32 $AltLba
        Write-U64LE $hdr 40 2048
        Write-U64LE $hdr 48 ([uint64]($TOTAL_SECTORS - 34))
        [Array]::Copy($DiskGuid, 0, $hdr, 56, 16)
        Write-U64LE $hdr 72 $EntryLba
        Write-U32LE $hdr 80 128
        Write-U32LE $hdr 84 128
        Write-U32LE $hdr 88 $EntriesCrc
        $hcrc = Get-Crc32 $hdr 92
        Write-U32LE $hdr 16 $hcrc
        return $hdr
    }

    $Mbr = New-Object byte[] $SECTOR
    $Mbr[446 + 4] = 0xEE
    Write-U32LE $Mbr (446 + 8) 1
    Write-U32LE $Mbr (446 + 12) ([uint32]($TOTAL_SECTORS - 1))
    $Mbr[510] = 0x55; $Mbr[511] = 0xAA

    $OutDir = Split-Path -Parent $OutImgFull
    if ($OutDir -and -not (Test-Path $OutDir)) {
        New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
    }

    $Fs = [System.IO.File]::Open($OutImgFull, [System.IO.FileMode]::Create, [System.IO.FileAccess]::Write, [System.IO.FileShare]::None)
    try {
        $Fs.SetLength([int64]$TOTAL_SECTORS * $SECTOR)
        $Fs.Position = 0
        $Fs.Write($Mbr, 0, $SECTOR)
        $Fs.Position = 1 * $SECTOR
        $h1 = New-GptHeader 1 ([uint64]($TOTAL_SECTORS - 1)) 2
        $Fs.Write($h1, 0, $SECTOR)
        $Fs.Position = 2 * $SECTOR
        $Fs.Write($Entries, 0, $Entries.Length)
        $Fs.Position = [int64]$ESP_START * $SECTOR
        $Fs.Write($EspImg, 0, $EspImg.Length)
        $Fs.Position = [int64]($TOTAL_SECTORS - 33) * $SECTOR
        $Fs.Write($Entries, 0, $Entries.Length)
        $Fs.Position = [int64]($TOTAL_SECTORS - 1) * $SECTOR
        $h2 = New-GptHeader ([uint64]($TOTAL_SECTORS - 1)) 1 ([uint64]($TOTAL_SECTORS - 33))
        $Fs.Write($h2, 0, $SECTOR)
    } finally {
        $Fs.Dispose()
    }

    $ImgSha = Get-FileSha256Hex $OutImgFull
    $ImgSize = (Get-Item $OutImgFull).Length
    $ImgBaseName = [System.IO.Path]::GetFileName($OutImgFull)

    $ShaFile = "$OutImgFull.sha256"
    $FilesList = "$OutImgFull.files.txt"

    $Utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText($ShaFile, "$ImgSha  $ImgBaseName`n", $Utf8NoBom)

    $ManifestLines = New-Object System.Collections.Generic.List[string]
    $ManifestLines.Add("# SiqodOS FAT32 ESP image manifest")
    $ManifestLines.Add("# Image: $ImgBaseName ($ImgSize bytes)")
    $ManifestLines.Add("# Image SHA-256: $ImgSha")
    $ManifestLines.Add("# Safety: READ-ONLY default (PartitionGate; no XHCI.ON, no STRICT.ON, no legacy WRITE.OK)")
    $ManifestLines.Add("# Columns: <sha256>  <bytes>  <esp_path>")

    $EfiSha = Get-Sha256Hex $EfiBytes
    $ManifestLines.Add(("{0}  {1,8}  \EFI\BOOT\BOOTX64.EFI" -f $EfiSha, $EfiBytes.Length))
    foreach ($item in $ElfItems) {
        $dSha = Get-Sha256Hex $item.Data
        $ManifestLines.Add(("{0}  {1,8}  \SQDIR001\{2}" -f $dSha, $item.Data.Length, $item.Name))
    }

    [System.IO.File]::WriteAllText($FilesList, (($ManifestLines -join "`n") + "`n"), $Utf8NoBom)

    Write-Host "Wrote FAT32 ESP image: $OutImgFull ($ImgSize bytes)"
    Write-Host "Image SHA-256        : $ImgSha"
    Write-Host "SHA-256 file         : $ShaFile"
    Write-Host "File manifest        : $FilesList"
    Write-Host ""
    Write-Host "ESP Contents:"
    for ($i = 4; $i -lt $ManifestLines.Count; $i++) {
        Write-Host ("  " + $ManifestLines[$i])
    }

    if ($StageDirFull) {
        Write-Host ""
        Write-Host "[3/3] Staging plain ESP file tree to: $StageDirFull ..."
        $StageBoot = Join-Path $StageDirFull "EFI\BOOT"
        $StageSq = Join-Path $StageDirFull "SQDIR001"
        New-Item -ItemType Directory -Force -Path $StageBoot | Out-Null
        New-Item -ItemType Directory -Force -Path $StageSq | Out-Null
        Copy-Item $BootEfiPath (Join-Path $StageBoot "BOOTX64.EFI") -Force
        foreach ($item in $ElfItems) {
            Copy-Item $item.Path (Join-Path $StageSq $item.Name) -Force
        }
        Write-Host "Staged files ready for manual copy to a FAT32-formatted USB drive:"
        Write-Host "  $StageBoot\BOOTX64.EFI"
        Write-Host "  $StageSq\*.elf ($($ElfItems.Count) files; no XHCI.ON / STRICT.ON / legacy WRITE.OK)"
    } else {
        Write-Host ""
        Write-Host "[3/3] Done. To also export a plain folder for USB file-copy, re-run with -StageDir <local-dir>."
    }
} finally {
    if (Test-Path $Tmp) {
        Remove-Item -Recurse -Force $Tmp -ErrorAction SilentlyContinue
    }
}
