#requires -Version 5.1
<#
Mouse-click helper for live UI verification. Brings the Discord main window to
the foreground, then clicks at coordinates relative to the window's top-left
(the same coordinate space as capture-window.ps1 output).

Usage:
  powershell -File tools\verify\click-window.ps1 -X 438 -Y 678
  powershell -File tools\verify\click-window.ps1 -X 438 -Y 678 -ForegroundOnly
#>
[CmdletBinding()]
param(
    [int]$X = -1,
    [int]$Y = -1,
    [string]$ProcessName = 'Discord',
    [int]$SettleMs = 600,
    [switch]$ForegroundOnly
)
$ErrorActionPreference = 'Stop'

if (-not ('AtInput' -as [type])) {
    Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class AtInput {
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int X, int Y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extraInfo);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }
}
"@
}
$candidates = @(Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne [IntPtr]::Zero })
if ($candidates.Count -eq 0) { throw "no $ProcessName process with a main window found" }
$proc = $candidates | Sort-Object StartTime | Select-Object -First 1
$hwnd = $proc.MainWindowHandle
[void][AtInput]::SetProcessDPIAware()
[void][AtInput]::ShowWindow($hwnd, 9)
Start-Sleep -Milliseconds 200
[void][AtInput]::SetForegroundWindow($hwnd)
Start-Sleep -Milliseconds 300
$rect = New-Object AtInput+RECT
if (-not [AtInput]::GetWindowRect($hwnd, [ref]$rect)) { throw 'GetWindowRect failed' }
$fg = [AtInput]::GetForegroundWindow()
if ($fg -ne $hwnd) {
    # First click on an inactive window only activates it; click a neutral title-bar spot first.
    [void][AtInput]::SetCursorPos($rect.Left + 620, $rect.Top + 14)
    Start-Sleep -Milliseconds 120
    [AtInput]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 50
    [AtInput]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 300
    [void][AtInput]::SetForegroundWindow($hwnd)
    Start-Sleep -Milliseconds 200
    $fg = [AtInput]::GetForegroundWindow()
}
Start-Sleep -Milliseconds $SettleMs
$isFg = ($fg -eq $hwnd)
Write-Output ("window pid={0} hwnd={1} rect=({2},{3})-({4},{5}) foreground={6}" -f $proc.Id, $hwnd, $rect.Left, $rect.Top, $rect.Right, $rect.Bottom, $isFg)
if ($ForegroundOnly) { if (-not $isFg) { throw 'could not bring Discord window to foreground' }; return }
if ($X -lt 0 -or $Y -lt 0) { throw 'X and Y must be non-negative window-relative coordinates' }
if (-not $isFg) { throw 'Discord window is not foreground; refusing to click' }
$sx = $rect.Left + $X
$sy = $rect.Top + $Y
[void][AtInput]::SetCursorPos($sx, $sy)
Start-Sleep -Milliseconds 150
[AtInput]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
Start-Sleep -Milliseconds 60
[AtInput]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
Write-Output ("clicked window-relative ({0},{1}) screen ({2},{3})" -f $X, $Y, $sx, $sy)