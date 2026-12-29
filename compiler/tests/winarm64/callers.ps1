# The callers of a DLL for Windows on ARM64 that Siqod did not write (`windows_arm64.rs`): .NET calls the exports of `mathlib.sq` with the convention of the system, the C runtime of the system calls
# one back from inside `qsort`, and the system starts a thread in another. Run by the PowerShell of an ARM64 Windows: callers.ps1 DLL COPY
param([string]$Dll, [string]$Copy)
$ErrorActionPreference = 'Stop'
"process $([Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture)"
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Threading;
public static class T {
    [StructLayout(LayoutKind.Sequential)] public struct Vec2 { public double x, y; }
    [StructLayout(LayoutKind.Sequential)] public struct Pair { public int a, b; }
    [StructLayout(LayoutKind.Sequential)] public struct Big { public long a, b, c; }
    delegate int I2(int a, int b);
    delegate long L0();
    delegate long L1(long a);
    delegate long L2(long a, long b);
    delegate long L4(long a, long b, long c, long d);
    delegate long L6(long a, long b, long c, long d, long e, long f);
    delegate long L10(long a, long b, long c, long d, long e, long f, long g, long h, long i, long j);
    delegate double Mixed(long a, double b, long c, double d, long e);
    delegate double D2(double a, double b);
    delegate float F1(float a);
    delegate double Dot(Vec2 a, Vec2 b);
    delegate Vec2 Stretch(Vec2 a, double k);
    delegate Pair Swap(Pair p);
    delegate Big Three(long a);
    delegate long Fill(IntPtr p, long n, long start);
    delegate IntPtr P0();
    [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr LoadLibraryW(string name);
    [DllImport("kernel32", CharSet = CharSet.Ansi)] static extern IntPtr GetProcAddress(IntPtr m, string name);
    [DllImport("kernel32")] static extern bool FreeLibrary(IntPtr m);
    [DllImport("kernel32", CharSet = CharSet.Unicode)] static extern IntPtr GetModuleHandleW(string name);
    [DllImport("kernel32")] static extern IntPtr CreateThread(IntPtr attributes, UIntPtr stack, IntPtr start, IntPtr arg, uint flags, out uint id);
    [DllImport("kernel32")] static extern uint WaitForSingleObject(IntPtr h, uint ms);
    [DllImport("kernel32")] static extern bool GetExitCodeThread(IntPtr h, out uint code);
    [DllImport("msvcrt", CallingConvention = CallingConvention.Cdecl)] static extern void qsort(long[] v, UIntPtr n, UIntPtr size, IntPtr compare);
    static T_ Get<T_>(IntPtr m, string name) { return (T_)(object)Marshal.GetDelegateForFunctionPointer(Addr(m, name), typeof(T_)); }
    static IntPtr Addr(IntPtr m, string name) { IntPtr p = GetProcAddress(m, name); if (p == IntPtr.Zero) throw new Exception("no export " + name); return p; }
    static void Is(object got, object want, string what) { if (!got.Equals(want)) throw new Exception(what + ": " + got + ", not " + want); }
    static IntPtr Load(string path) { IntPtr m = LoadLibraryW(path); if (m == IntPtr.Zero) throw new Exception("error " + Marshal.GetLastWin32Error() + " loading " + path); return m; }
    static void Every(IntPtr m) {
        var add = Get<I2>(m, "add_i32");
        Is(add(2, 3), 5, "add"); Is(add(int.MinValue, 0), int.MinValue, "add"); Is(add(-1, -1), -2, "add");
        long junk = 0x123456789abc0000;
        Is(Get<L4>(m, "narrow")(junk | 0xff, junk | 0xff, junk | 0xfffe, junk | 0xffff), -1000000L + 2550000 - 200 + 65535, "narrow");
        Is(Get<L6>(m, "sum6")(1, 2, 3, 4, 5, 6), 91L, "sum6");
        Is(Get<L10>(m, "sum10")(1, 2, 3, 4, 5, 6, 7, 8, 9, 10), 385L, "sum10");
        Is(Get<Mixed>(m, "mixed")(1, 2.0, 3, 4.0, 5), 54321.0, "mixed");
        Is(Get<D2>(m, "scale")(1.5, 4.0), 6.0, "scale");
        Is(Get<F1>(m, "half")(3.0f), 1.5f, "half");
        Vec2 a, b; a.x = 1; a.y = 2; b.x = 3; b.y = 4;
        Is(Get<Dot>(m, "dot")(a, b), 11.0, "dot");
        Vec2 s = Get<Stretch>(m, "stretch")(b, 2.0); Is(s.x, 6.0, "stretch"); Is(s.y, 8.0, "stretch");
        Pair p; p.a = 1; p.b = -2; Pair q = Get<Swap>(m, "swap")(p); Is(q.a, -2, "swap"); Is(q.b, 1, "swap");
        Big t = Get<Three>(m, "three")(7); Is(t.a, 7L, "three"); Is(t.b, 14L, "three"); Is(t.c, 21L, "three");
        IntPtr buf = Marshal.AllocHGlobal(260);
        Get<Fill>(m, "fill")(buf, 260, 250); Is(Marshal.ReadByte(buf, 6), (byte)0, "fill"); Is(Marshal.ReadByte(buf, 259), (byte)253, "fill");
        Marshal.FreeHGlobal(buf);
        Is(Get<L1>(m, "squares_total")(1000), 332833500L, "squares");
    }
    static void Traps(IntPtr m) {
        var add = Get<I2>(m, "checked_add"); var divide = Get<L2>(m, "divide"); var count = Get<L0>(m, "siq_trap_count"); var text = Get<P0>(m, "siq_trap_message");
        long before = count();
        Is(add(int.MaxValue, 1), 0, "trap"); Is(Marshal.PtrToStringAnsi(text()), "integer overflow: does not fit in I32", "message");
        Is(divide(7, 0), 0L, "trap"); Is(Marshal.PtrToStringAnsi(text()), "division by zero", "message"); Is(divide(7, 2), 3L, "after a trap");
        Vec2 v; v.x = 1; v.y = 2; Vec2 z = Get<Stretch>(m, "stretch")(v, -1.0); Is(z.x, 0.0, "a struct of a trap"); Is(z.y, 0.0, "a struct of a trap");
        for (int k = 0; k < 20000; k++) Is(add(int.MinValue, -1), 0, "trap");
        Is(count() - before, 20003L, "traps");
    }
    public static void Run(string dll, string copy) {
        IntPtr m = Load(dll), n = Load(copy);
        Every(m); Every(n); Console.WriteLine("every export");
        Traps(m); Is(Get<L0>(n, "siq_trap_count")(), 0L, "the copy has its own count"); Console.WriteLine("traps");
        // Eight threads that .NET made.
        Exception bad = null; var ts = new Thread[8];
        for (int i = 0; i < 8; i++) { long k = 100 + i; ts[i] = new Thread(() => { try { var f = Get<L1>(m, "squares_total"); var add = Get<I2>(m, "checked_add");
            for (int r = 0; r < 2000; r++) { Is(f(k), (k - 1) * k * (2 * k - 1) / 6, "squares on a thread"); if (r % 100 == 7) Is(add(int.MaxValue, 1), 0, "trap on a thread"); } } catch (Exception e) { bad = e; } }); ts[i].Start(); }
        foreach (var t in ts) t.Join();
        if (bad != null) throw bad;
        Console.WriteLine("threads");
        // The start of a thread of the system is an export (the result is the exit code).
        for (int i = 0; i < 50; i++) { uint id, code; IntPtr h = CreateThread(IntPtr.Zero, UIntPtr.Zero, Addr(m, "fact"), new IntPtr(10), 0, out id); WaitForSingleObject(h, 60000); GetExitCodeThread(h, out code); Is(code, 3628800u, "a thread that starts in an export"); }
        Console.WriteLine("thread start");
        // The C runtime sorts with an export as its comparison: the registers it keeps across the call come back.
        var v = new long[5000]; long seed = 1; for (int i = 0; i < v.Length; i++) { seed = (seed * 48271) % 2147483647; v[i] = seed; }
        var w = (long[])v.Clone(); Array.Sort(w); qsort(v, new UIntPtr(5000u), new UIntPtr(8u), Addr(m, "compare"));
        for (int i = 0; i < v.Length; i++) Is(v[i], w[i], "sorted");
        Console.WriteLine("qsort");
        FreeLibrary(m); FreeLibrary(n); Is(GetModuleHandleW(System.IO.Path.GetFileName(dll)), IntPtr.Zero, "unloaded");
        long start = 0; for (int i = 0; i < 205; i++) { IntPtr l = Load(dll); Is(Get<L1>(l, "squares_total")(100), 328350L, "again"); FreeLibrary(l);
            if (i == 4) start = System.Diagnostics.Process.GetCurrentProcess().PrivateMemorySize64; }
        long grown = System.Diagnostics.Process.GetCurrentProcess().PrivateMemorySize64 - start; if (grown > 32 << 20) throw new Exception("200 loads grew the process by " + grown);
        Console.WriteLine("loaded and freed 200 times");
    }
}
'@
[T]::Run($Dll, $Copy)
