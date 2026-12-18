#requires -Version 5.1
<#
Foreground window screenshot helper for AlwaysTrust verification evidence.
Brings the Discord (Sunbird) main window to the foreground, waits for GPUI to
render a frame, and captures its window rectangle to a PNG.

Usage:
  powershell -File tools\verify\capture-window.ps1 -List
  powershell -File tools\verify\capture-window.ps1 -OutFile docs\evidence\<run>\<name>.png
#>
[CmdletBinding()]
param(
    [string]$OutFile = '',
    [string]$ProcessName = 'Discord',
    [int]$SettleMs = 700,
    [switch]$List
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

if (-not ('AtWin32' -as [type])) {
    Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class AtWin32 {
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int X, int Y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extraInfo);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }
}
"@
}

$candidates = @(Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne [IntPtr]::Zero })
if ($candidates.Count -eq 0) { throw "no $ProcessName process with a main window found" }
$proc = $candidates | Sort-Object StartTime | Select-Object -First 1
$hwnd = $proc.MainWindowHandle

[void][AtWin32]::SetProcessDPIAware()
if ($List) {
    $rect = New-Object AtWin32+RECT
    if (-not [AtWin32]::GetWindowRect($hwnd, [ref]$rect)) { throw 'GetWindowRect failed' }
    Write-Output ("discord pid={0} hwnd={1} rect=({2},{3})-({4},{5}) size={6}x{7}" -f $proc.Id, $hwnd, $rect.Left, $rect.Top, $rect.Right, $rect.Bottom, ($rect.Right - $rect.Left), ($rect.Bottom - $rect.Top))
    return
}

if (-not $OutFile) { throw 'OutFile is required unless -List is used' }
[void][AtWin32]::ShowWindow($hwnd, 9)
Start-Sleep -Milliseconds 200
[void][AtWin32]::SetForegroundWindow($hwnd)
Start-Sleep -Milliseconds 300
if (-not ('AtWin32' -as [type]) -or [AtWin32]::GetForegroundWindow() -ne $hwnd) {
    $r0 = New-Object AtWin32+RECT
    if ([AtWin32]::GetWindowRect($hwnd, [ref]$r0)) {
        [void][AtWin32]::SetCursorPos($r0.Left + 620, $r0.Top + 14)
        Start-Sleep -Milliseconds 120
        [AtWin32]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 50
        [AtWin32]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 300
        [void][AtWin32]::SetForegroundWindow($hwnd)
        Start-Sleep -Milliseconds 200
    }
}
Start-Sleep -Milliseconds $SettleMs
$rect = New-Object AtWin32+RECT
if (-not [AtWin32]::GetWindowRect($hwnd, [ref]$rect)) { throw 'GetWindowRect failed' }
$w = $rect.Right - $rect.Left
$h = $rect.Bottom - $rect.Top
if ($w -le 0 -or $h -le 0) { throw 'window rect is empty' }

$bmp = New-Object System.Drawing.Bitmap($w, $h)
$gfx = [System.Drawing.Graphics]::FromImage($bmp)
try {
    $gfx.CopyFromScreen($rect.Left, $rect.Top, 0, 0, (New-Object System.Drawing.Size($w, $h)))
    $dir = Split-Path -Parent $OutFile
    if ($dir -and -not (Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Force -Path $dir | Out-Null }
    $bmp.Save($OutFile, [System.Drawing.Imaging.ImageFormat]::Png)
} finally {
    $gfx.Dispose()
    $bmp.Dispose()
}
$fi = Get-Item -LiteralPath $OutFile
Write-Output ("captured {0} ({1}x{2}, {3} bytes) from discord pid={4}" -f $OutFile, $w, $h, $fi.Length, $proc.Id)