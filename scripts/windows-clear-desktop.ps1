# Clears a CI runner's desktop before a test that looks at the screen or injects input into the app's window.
#
# GitHub's Windows runners sometimes show their agent's own console window (Windows Terminal,
# CASCADIA_HOSTING_WINDOW_CLASS, "...\HostedComputeAgent\hosted-compute-agent") over the desktop, in front and with
# the foreground. The app's window then can't come in front (Windows' foreground lock), injected taps land on the
# console, and screen pixels read the console's. This minimizes every visible top-level window that is not the
# desktop's own, so the test's window is the first thing on the screen. For CI only: on a machine of one's own it
# would minimize one's windows.
#
# The foreground is not this script's: once the console is minimized the desktop (Progman) has it, and Windows lets
# no other process take it from there unless it gave the last input. The tests take it as a user's click would give
# it (an input of their own, then SetForegroundWindow) and check the screen shows their window where they look.
$ErrorActionPreference = 'Stop'

Add-Type @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class KompozDesktop {
    delegate bool EnumProc(IntPtr hwnd, IntPtr data);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc proc, IntPtr data);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool IsIconic(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr hwnd, int cmd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr hwnd, StringBuilder name, int size);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr hwnd, StringBuilder text, int size);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
    struct Rect { public int Left, Top, Right, Bottom; }
    const int SW_MINIMIZE = 6;

    // The desktop's own windows, which minimizing would not help with (or would break): the shell's edge input
    // window (EdgeUiInputTopWndClass) included, which draws nothing and is back at once.
    static readonly HashSet<string> Keep = new HashSet<string> {
        "Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "EdgeUiInputTopWndClass",
    };

    public static List<string> MinimizeOthers() {
        var done = new List<string>();
        EnumWindows((hwnd, _) => {
            if (!IsWindowVisible(hwnd) || IsIconic(hwnd)) return true;
            var cls = new StringBuilder(256);
            GetClassName(hwnd, cls, cls.Capacity);
            if (Keep.Contains(cls.ToString())) return true;
            Rect r;
            // (zero-sized helper windows: nothing on the screen)
            if (!GetWindowRect(hwnd, out r) || r.Right <= r.Left || r.Bottom <= r.Top) return true;
            var title = new StringBuilder(256);
            GetWindowText(hwnd, title, title.Capacity);
            ShowWindow(hwnd, SW_MINIMIZE);
            done.Add(cls + " \"" + title + "\"");
            return true;
        }, IntPtr.Zero);
        return done;
    }
}
'@

$minimized = [KompozDesktop]::MinimizeOthers()
foreach ($w in $minimized) { Write-Host "windows-clear-desktop: minimized $w" }
if ($minimized.Count -eq 0) { Write-Host 'windows-clear-desktop: the desktop was clear' }
# (minimizing animates: let the windows leave the screen before the test looks at it)
Start-Sleep -Milliseconds 500
