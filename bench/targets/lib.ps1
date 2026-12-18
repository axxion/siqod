# Measurement helpers for bench/targets (PowerShell 5.1 or 7, Windows). Dot-source this file.
#
#   Measure-Proc EXE ARGS [-Cwd DIR] [-Stdin FILE]   one run: wall ms, peak working set (MiB, the operating system's own
#                                                   PeakWorkingSetSize of the process), CPU ms, exit code, SHA-256 of stdout
#   Measure-Cases CASES RUNS                        CASES is an ordered hashtable name -> scriptblock that returns one
#                                                   Measure-Proc result; the cases run interleaved (A B C A B C ...) RUNS
#                                                   rounds; per case: the first run (cold), the minimum, the median and
#                                                   `Var`, the difference of the minimum of the odd rounds and of the
#                                                   even rounds in percent of the minimum (above 10: the minimum is not
#                                                   reproducible on this machine at this load; the caller repeats it)
#   Get-Load                                        cores, processor load now (three one-second samples), processes
Add-Type -TypeDefinition @"
using System; using System.Diagnostics; using System.Runtime.InteropServices; using System.IO; using System.Security.Cryptography; using System.Text;
public static class Probe {
  [StructLayout(LayoutKind.Sequential)] public struct PMC { public uint cb; public uint PageFaultCount; public UIntPtr PeakWorkingSetSize; public UIntPtr WorkingSetSize; public UIntPtr QuotaPeakPagedPoolUsage; public UIntPtr QuotaPagedPoolUsage; public UIntPtr QuotaPeakNonPagedPoolUsage; public UIntPtr QuotaNonPagedPoolUsage; public UIntPtr PagefileUsage; public UIntPtr PeakPagefileUsage; }
  [DllImport("psapi.dll", SetLastError=true)] static extern bool GetProcessMemoryInfo(IntPtr h, out PMC c, uint cb);
  public static double[] Run(string exe, string args, string cwd, string stdin, out string hash) {
    var psi = new ProcessStartInfo(exe, args); psi.UseShellExecute = false; psi.RedirectStandardOutput = true; psi.RedirectStandardError = true;
    bool hasIn = stdin != null && stdin != ""; psi.RedirectStandardInput = hasIn; if (cwd != null && cwd != "") psi.WorkingDirectory = cwd; psi.CreateNoWindow = true;
    var sha = SHA256.Create(); var sw = Stopwatch.StartNew(); var p = Process.Start(psi);
    var errT = p.StandardError.ReadToEndAsync();
    if (hasIn) { var b = File.ReadAllBytes(stdin); p.StandardInput.BaseStream.Write(b, 0, b.Length); p.StandardInput.Close(); }
    var o = p.StandardOutput.BaseStream; var buf = new byte[65536]; int n;
    while ((n = o.Read(buf, 0, buf.Length)) > 0) sha.TransformBlock(buf, 0, n, null, 0);
    p.WaitForExit(); sw.Stop(); sha.TransformFinalBlock(buf, 0, 0); hash = BitConverter.ToString(sha.Hash).Replace("-", "").Substring(0, 16);
    PMC c = new PMC(); c.cb = (uint)Marshal.SizeOf(typeof(PMC)); GetProcessMemoryInfo(p.Handle, out c, c.cb);
    double cpu = p.TotalProcessorTime.TotalMilliseconds; int code = p.ExitCode; errT.Wait(); p.Close();
    return new double[] { sw.Elapsed.TotalMilliseconds, (double)c.PeakWorkingSetSize.ToUInt64() / 1048576.0, cpu, code };
  }
}
"@

function Measure-Proc([string]$Exe, [string]$ArgLine, [string]$Cwd = "", [string]$Stdin = "") {
    $h = ""
    $r = [Probe]::Run($Exe, $ArgLine, $Cwd, $Stdin, [ref]$h)
    [pscustomobject]@{ Ms = $r[0]; MiB = $r[1]; CpuMs = $r[2]; Code = [int]$r[3]; Hash = $h }
}

function Measure-Cases($Cases, [int]$Runs, [string]$Field = "Ms") {
    $samples = @{}; $first = @{}; $codes = @{}; $hashes = @{}; $mib = @{}; $ms = @{}
    foreach ($k in $Cases.Keys) { $samples[$k] = New-Object System.Collections.ArrayList; $mib[$k] = 1e30; $ms[$k] = 1e30 }
    for ($i = 0; $i -lt $Runs; $i++) {
        foreach ($k in $Cases.Keys) {
            $r = & $Cases[$k]
            [void]$samples[$k].Add($r.$Field)
            if ($r.MiB -lt $mib[$k]) { $mib[$k] = $r.MiB }; if ($r.Ms -lt $ms[$k]) { $ms[$k] = $r.Ms }
            if ($i -eq 0) { $first[$k] = $r.$Field }
            $codes[$k] = $r.Code; $hashes[$k] = $r.Hash
        }
    }
    $out = [ordered]@{}
    foreach ($k in $Cases.Keys) {
        $s = $samples[$k]; $sorted = $s | Sort-Object
        $min = $sorted[0]; $med = $sorted[[int][math]::Floor($sorted.Count / 2)]
        $odd = @(); $even = @()
        for ($j = 0; $j -lt $s.Count; $j++) { if ($j % 2 -eq 0) { $even += $s[$j] } else { $odd += $s[$j] } }
        $mo = ($odd | Measure-Object -Minimum).Minimum; $me = ($even | Measure-Object -Minimum).Minimum
        $var = if ($min -gt 0 -and $odd.Count -gt 0) { 100.0 * [math]::Abs($mo - $me) / $min } else { 0.0 }
        $out[$k] = [pscustomobject]@{ First = $first[$k]; Min = $min; Median = $med; Var = $var; MinMiB = $mib[$k]; MinMs = $ms[$k]; Code = $codes[$k]; Hash = $hashes[$k]; N = $s.Count }
    }
    $out
}

function Get-Load {
    $cores = [Environment]::ProcessorCount
    $cpu = @()
    for ($i = 0; $i -lt 3; $i++) {
        try { $cpu += (Get-CimInstance Win32_Processor -ErrorAction Stop | Measure-Object -Property LoadPercentage -Average).Average } catch { }
        Start-Sleep -Milliseconds 700
    }
    $avg = if ($cpu.Count) { [math]::Round(($cpu | Measure-Object -Average).Average, 0) } else { -1 }
    $procs = (Get-Process).Count
    $busy = (Get-Process | Where-Object { $_.ProcessName -match '^(siq|rustc|cargo|cc1|link|python|node|ld)' }).Count
    "{0} logical cores, processor load {1} %, {2} processes ({3} compiler or tool processes among them)" -f $cores, $avg, $procs, $busy
}

function Fmt([double]$x, [int]$d = 1) { $x.ToString("F$d", [Globalization.CultureInfo]::InvariantCulture) }
