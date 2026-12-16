# Run against a disposable hidden WinForms workspace. No browser profile or website is needed.
param([string]$Preview = 'target/release/redcode-preview.exe')
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class BrowserChild {
    public static IntPtr Child(IntPtr parent) { return FindWindowEx(parent, IntPtr.Zero, null, null); }
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hwnd, [Out] int[] r);
    [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr hwnd, int key);
}
'@
$hostForm = New-Object System.Windows.Forms.Form
$hostForm.ClientSize = New-Object System.Drawing.Size(1000, 800)
$owner = $hostForm.Handle
$hostForm.ClientSize = New-Object System.Drawing.Size(1000, 800)
$exe = (Resolve-Path -LiteralPath $Preview).Path
$start = New-Object System.Diagnostics.ProcessStartInfo
$start.FileName = $exe
$start.Arguments = "--workspace $PID $($owner.ToInt64())"
$start.UseShellExecute = $false
$start.RedirectStandardInput = $true
$start.CreateNoWindow = $true
$child = [System.Diagnostics.Process]::Start($start)
function Wait-BrowserFrame([bool]$shown, [int]$w, [int]$h) {
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    do {
        [System.Windows.Forms.Application]::DoEvents()
        if ($child.HasExited) {throw "Browser exited early with $($child.ExitCode)"}
        $hwnd = [BrowserChild]::Child($owner)
        if ($hwnd -ne [IntPtr]::Zero) {
            $rect = New-Object 'int[]' 4
            [void][BrowserChild]::GetClientRect($hwnd, $rect)
            $visible = ([BrowserChild]::GetWindowLong($hwnd,-16) -band 0x10000000) -ne 0
            if (($visible -eq $shown) -and (!$shown -or ($rect[2] -eq $w -and $rect[3] -eq $h))) { return $hwnd }
        }
        Start-Sleep -Milliseconds 20
    } while ($watch.Elapsed.TotalSeconds -lt 18)
    $parentSize = New-Object 'int[]' 4
    [void][BrowserChild]::GetClientRect($owner, $parentSize)
    throw "Missing browser placement. Visible=$visible client=$rect child=$hwnd parent=$parentSize"
}
try {
    $child.StandardInput.WriteLine("20000 5000 100000 100000")
    $first = Wait-BrowserFrame $true 800 760
    $child.StandardInput.WriteLine("0 0 0 0")
    [void](Wait-BrowserFrame $false 0 0)
    $child.StandardInput.WriteLine("10000 10000 80000 90000")
    if ((Wait-BrowserFrame $true 700 640) -ne $first) {throw 'Switching tabs replaced the WebView host'}
    $child.StandardInput.Close()
    for ($i = 0; $i -lt 500 -and !$child.HasExited; $i++) {
        [System.Windows.Forms.Application]::DoEvents()
        Start-Sleep -Milliseconds 20
    }
    if (!$child.HasExited -or $child.ExitCode -ne 0) {throw 'Tab failed to shut down on EOF'}
    Write-Output 'Passed. Child placement, hide, restore, resize and close verified.'
} finally {
    $child.StandardInput.Close()
    $hostForm.Dispose()
    $child.Dispose()
}
