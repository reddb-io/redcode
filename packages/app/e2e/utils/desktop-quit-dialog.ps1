param([int]$Owner, [long]$ParentHandle, [string]$Button, [switch]$Diagnostic)
$ErrorActionPreference = 'Stop'

Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class QuitDialog {
    public class Window {
        public IntPtr Handle;
        public string Text;
        public string Class;
    }

    private delegate bool Enumerator(IntPtr window, IntPtr parameter);
    [DllImport("user32.dll")] private static extern bool EnumWindows(Enumerator callback, IntPtr parameter);
    [DllImport("user32.dll", SetLastError = true)] private static extern bool EnumDesktopWindows(IntPtr desktop, Enumerator callback, IntPtr parameter);
    [DllImport("user32.dll")] private static extern bool EnumThreadWindows(uint thread, Enumerator callback, IntPtr parameter);
    [DllImport("user32.dll")] private static extern IntPtr GetThreadDesktop(uint thread);
    [DllImport("user32.dll")] private static extern bool EnumChildWindows(IntPtr window, Enumerator callback, IntPtr parameter);
    [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
    [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] private static extern bool IsWindowEnabled(IntPtr window);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetWindowText(IntPtr window, StringBuilder text, int count);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetClassName(IntPtr window, StringBuilder text, int count);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern IntPtr SendMessageTimeout(IntPtr window, uint message, UIntPtr capacity, StringBuilder text, uint flags, uint milliseconds, out UIntPtr result);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32.dll", SetLastError = true)] private static extern bool PostMessage(IntPtr window, uint message, IntPtr wParam, IntPtr lParam);

    private static Window Describe(IntPtr handle, bool child) {
        var text = new StringBuilder(256);
        var kind = new StringBuilder(128);
        GetClassName(handle, kind, kind.Capacity);
        if (child) {
            UIntPtr read;
            SendMessageTimeout(handle, 0x000D, new UIntPtr((uint)text.Capacity), text, 2, 1000, out read); // WM_GETTEXT
        } else {
            GetWindowText(handle, text, text.Capacity);
        }
        return new Window { Handle = handle, Text = text.ToString().Replace("&", ""), Class = kind.ToString() };
    }

    public static uint Owner(IntPtr parent) {
        uint pid;
        GetWindowThreadProcessId(parent, out pid);
        return pid;
    }

    public static List<Window> OwnedWindows(uint owner, IntPtr parent) {
        var windows = new List<Window>();
        Enumerator visit = (window, _) => {
            uint pid;
            GetWindowThreadProcessId(window, out pid);
            if (pid == owner && IsWindowVisible(window) && !windows.Exists(item => item.Handle == window))
                windows.Add(Describe(window, false));
            return true;
        };
        uint pidForParent;
        var thread = GetWindowThreadProcessId(parent, out pidForParent);
        if (pidForParent == owner) {
            var desktop = GetThreadDesktop(thread);
            if (desktop != IntPtr.Zero) EnumDesktopWindows(desktop, visit, IntPtr.Zero);
            using (var process = System.Diagnostics.Process.GetProcessById((int)owner)) {
                foreach (System.Diagnostics.ProcessThread item in process.Threads)
                    EnumThreadWindows((uint)item.Id, visit, IntPtr.Zero);
            }
        }
        EnumWindows(visit, IntPtr.Zero);
        return windows;
    }

    public static List<Window> Buttons(IntPtr parent) {
        var buttons = new List<Window>();
        EnumChildWindows(parent, (window, _) => {
            if (IsWindowVisible(window) && IsWindowEnabled(window)) {
                var item = Describe(window, true);
                if (item.Class == "Button" && item.Text.Length != 0) buttons.Add(item);
            }
            return true;
        }, IntPtr.Zero);
        return buttons;
    }

    public static bool Click(IntPtr button) { return PostMessage(button, 0x00F5, IntPtr.Zero, IntPtr.Zero); } // BM_CLICK
}
'@

$parent = [IntPtr]::new($ParentHandle)
$windows = @([QuitDialog]::OwnedWindows([uint32]$Owner, $parent))
$dialogs = @($windows | Where-Object { $_.Text -ceq 'Quit Redcode' })
$buttons = @()
if ($dialogs.Count -eq 1) { $buttons = @([QuitDialog]::Buttons($dialogs[0].Handle)) }

if ($Diagnostic) {
  ConvertTo-Json -Compress -InputObject @{
    expectedOwner = $Owner
    nativeOwner = [QuitDialog]::Owner($parent)
    automationSession = [System.Diagnostics.Process]::GetCurrentProcess().SessionId
    windows = @($windows | Select-Object Text, Class)
  }
} elseif ($Button) {
  $matching = @($buttons | Where-Object { $_.Text -ceq $Button })
  if ($matching.Count -ne 1) { throw "Expected one native dialog button named '$Button'" }
  [void][QuitDialog]::SetForegroundWindow($dialogs[0].Handle)
  if (-not [QuitDialog]::Click($matching[0].Handle)) { throw "Could not click native button '$Button'" }
} else {
  ConvertTo-Json -Compress -InputObject @($buttons | ForEach-Object { $_.Text })
}
