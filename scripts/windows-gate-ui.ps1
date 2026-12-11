# windows-gate-ui.ps1 <gate dir>: run by an InteractiveToken scheduled task (WebView2 needs the
# logged-on user's session). Starts `viper.exe --self-test-ui` on a hidden desktop, so nothing shows
# on a player's screen, and writes its output and exit code into the gate dir.
param([string]$Dir)
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @"
using System; using System.Runtime.InteropServices;
public static class GateDesk {
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct SI { public int cb; public string r; public string desk; public string title; public int x,y,w,h,cx,cy,fill,flags; public short show, r2; public IntPtr r3, i, o, e; }
  [StructLayout(LayoutKind.Sequential)] public struct PI { public IntPtr hp, ht; public int pid, tid; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode, SetLastError=true)] public static extern IntPtr CreateDesktop(string n, IntPtr d, IntPtr m, int f, uint a, IntPtr s);
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)] public static extern bool CreateProcess(string app, string cmd, IntPtr pa, IntPtr ta, bool inh, uint fl, IntPtr env, string cwd, ref SI si, out PI pi);
  [DllImport("kernel32.dll")] public static extern uint WaitForSingleObject(IntPtr h, uint ms);
  [DllImport("kernel32.dll")] public static extern bool GetExitCodeProcess(IntPtr h, out uint code);
  [DllImport("kernel32.dll")] public static extern bool TerminateProcess(IntPtr h, uint code);
  public static int Run(string desk, string cmd, string cwd, uint ms) {
    IntPtr d = CreateDesktop(desk, IntPtr.Zero, IntPtr.Zero, 0, 0x10000000, IntPtr.Zero);
    if (d == IntPtr.Zero) throw new Exception("CreateDesktop " + Marshal.GetLastWin32Error());
    SI si = new SI(); si.cb = Marshal.SizeOf(si); si.desk = "WinSta0\\" + desk; PI pi;
    if (!CreateProcess(null, cmd, IntPtr.Zero, IntPtr.Zero, false, 0x08000000, IntPtr.Zero, cwd, ref si, out pi)) throw new Exception("CreateProcess " + Marshal.GetLastWin32Error());
    if (WaitForSingleObject(pi.hp, ms) != 0) { TerminateProcess(pi.hp, 1); return -999; }
    uint code; GetExitCodeProcess(pi.hp, out code); return (int)code;
  }
}
"@
try {
  # A private profile for this run: the gate never touches the player's VIper settings or logs.
  $env:LOCALAPPDATA = "$Dir\lad"; $env:TEMP = "$Dir\tmp"; $env:TMP = "$Dir\tmp"
  New-Item -ItemType Directory -Force "$Dir\lad", "$Dir\tmp" | Out-Null
  @"
`$p = Start-Process -FilePath '$Dir\viper.exe' -ArgumentList '--self-test-ui','30' -WorkingDirectory '$Dir' -Wait -PassThru -RedirectStandardOutput '$Dir\ui-out.txt' -RedirectStandardError '$Dir\ui-err.txt'
exit `$p.ExitCode
"@ | Set-Content -Encoding ascii "$Dir\ui-run.ps1"
  $cmd = "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$Dir\ui-run.ps1`""
  $code = [GateDesk]::Run("vipergate" + $PID, $cmd, $Dir, 90000)
  # Whatever is still running from the gate folder (a launcher that never answered) goes.
  Get-CimInstance Win32_Process | ? { $_.ExecutablePath -like "$Dir\*" } | % { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
  if ($code -eq -999) { "timed out: viper.exe --self-test-ui did not finish in 90 s" | Add-Content "$Dir\ui-err.txt" }
  "$code" | Set-Content "$Dir\ui-code.txt"
} catch {
  "error: $_" | Set-Content "$Dir\ui-err.txt"
  "-998" | Set-Content "$Dir\ui-code.txt"
}
