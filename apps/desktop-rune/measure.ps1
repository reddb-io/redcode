param([int]$ClientId, [int]$Seconds, [int]$Settle)
$ErrorActionPreference = 'Stop'
# Size only the benchmark's own native window. Do not manipulate other open clients.
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class BenchWindow {
  [StructLayout(LayoutKind.Sequential)]
  public struct Rect { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out Rect r);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out Rect r);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr z, int x, int y, int w, int height, uint flags);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("kernel32.dll")] public static extern bool GetSystemTimes(out long idle, out long kernel, out long user);
  public static long[] Busy(){
    long i,k,u;
    GetSystemTimes(out i,out k,out u);
    return new long[]{k+u-i,k+u};
  }
}
'@
$proc=Get-Process -Id $ClientId
$timer=[Diagnostics.Stopwatch]::StartNew()
do {
    $proc.Refresh()
    $handle=$proc.MainWindowHandle
    if ($proc.HasExited -or $timer.Elapsed.TotalSeconds -gt 45) { throw 'Native window unavailable' }
    if ($handle -eq 0) { Start-Sleep -Milliseconds 100 }
} while ($handle -eq 0)
$window=[BenchWindow+Rect]::new()
$client=[BenchWindow+Rect]::new()
for ($pass=0; $pass -lt 4; $pass++) {
    if (![BenchWindow]::GetWindowRect($handle,[ref]$window) -or ![BenchWindow]::GetClientRect($handle,[ref]$client)){throw 'Cannot inspect client area'}
    if($client.R -eq 1280 -and $client.B -eq 800){break}
    $w=1280+$window.R-$window.L-$client.R
    $h=800+$window.B-$window.T-$client.B
    if(![BenchWindow]::SetWindowPos($handle,[IntPtr]::Zero,0,0,$w,$h,22)){throw 'Cannot match window dimensions'}
    Start-Sleep -Milliseconds 350
}
$initialCpu=$proc.TotalProcessorTime.TotalSeconds
$phase=[Diagnostics.Stopwatch]::StartNew()
$rows=[Collections.Generic.List[object]]::new()
while($true){
    $proc.Refresh()
    if($proc.HasExited -or ![BenchWindow]::IsWindowVisible($handle) -or [BenchWindow]::IsIconic($handle)) { throw 'Window closed, hidden or minimized during comparison' }
    if(![BenchWindow]::GetClientRect($handle,[ref]$client) -or $client.R -ne 1280 -or $client.B -ne 800){throw "Window size changed to $($client.R) x $($client.B)"}
    $system=[BenchWindow]::Busy()
    $rows.Add([pscustomobject]@{
        at=$phase.Elapsed.TotalSeconds
        cpu=$proc.TotalProcessorTime.TotalSeconds
        resident=$proc.WorkingSet64
        privateBytes=$proc.PrivateMemorySize64
        machineBusy=$system[0]
        machineTotal=$system[1]
    })
    if ($phase.Elapsed.TotalSeconds -ge ($Seconds+$Settle)) {break}
    Start-Sleep -Milliseconds 500
}
[pscustomobject]@{
    dpi=[BenchWindow]::GetDpiForWindow($handle)
    width=$client.R
    height=$client.B
    cores=[Environment]::ProcessorCount
    initialCpu=$initialCpu
    samples=$rows
} | ConvertTo-Json -Compress -Depth 4
