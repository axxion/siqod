# Interpreter against native on the programs of this directory (Windows).
#
#   powershell -File bench\interp\run.ps1 [-Siq path\to\siq.exe] [-Runs 3] [-Out dir]
#
# Each program runs on `siq run` (the interpreter) and as a native executable built by `siq build`; the best of
# -Runs is printed, the outputs must be equal. `siq run` includes the compiler's front end (a fixed cost of a
# second or two, shown as "start": the time of `siq run` on an empty `main`).
param(
    [string]$Siq = "bin\siq.exe",
    [int]$Runs = 3,
    [string]$Out = "$env:TEMP\siqod-interp-bench"
)
$ErrorActionPreference = "Continue"
New-Item -ItemType Directory -Force $Out | Out-Null
$here = Split-Path -Parent $MyInvocation.MyCommand.Path

function Best([scriptblock]$run) {
    $best = [double]::MaxValue
    $text = ""
    for ($i = 0; $i -lt $Runs; $i++) {
        $sw = [Diagnostics.Stopwatch]::StartNew()
        $text = (& $run | Out-String).Trim()
        $sw.Stop()
        if ($sw.Elapsed.TotalSeconds -lt $best) { $best = $sw.Elapsed.TotalSeconds }
    }
    return @($best, $text)
}

"{0,-12} {1,10} {2,10} {3,8}  {4}" -f "program", "interp s", "native s", "ratio", "output"
foreach ($f in Get-ChildItem "$here\*.sq" | Sort-Object Name) {
    $name = $f.BaseName
    $exe = Join-Path $Out "$name.exe"
    & $Siq build $f.FullName -o $exe 2>&1 | Out-Null
    $n = Best { & $exe }
    $i = Best { & $Siq run $f.FullName 2>&1 }
    $ratio = if ($n[0] -gt 0) { $i[0] / $n[0] } else { 0 }
    $same = if ($n[1] -eq $i[1]) { $n[1] } else { "DIFFERENT: native '$($n[1])' interp '$($i[1])'" }
    "{0,-12} {1,10:N3} {2,10:N3} {3,7:N0}x  {4}" -f $name, $i[0], $n[0], $ratio, $same
}
