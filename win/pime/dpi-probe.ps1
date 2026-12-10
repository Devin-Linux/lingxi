# DPI probe: activate a target window, type via real keystrokes (TSF/IME path),
# screenshot our LibImeWindow popup(s) at physical pixels, dump dpi-debug.log.
# Usage: powershell -File dpi-probe.ps1 -Target notepad|edge [-Pinyin nihao]
param(
  [string]$Target = 'notepad',
  [string]$Pinyin = 'nihao',
  [int]$ImeSwitches = 1,
  [string]$OutDir = 'D:\dev\lingxi\win\pime\probe-out'
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing

Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public class W32 {
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr ctx);
  public static void MakeDpiAware() { SetProcessDpiAwarenessContext(new IntPtr(-4)); }
  public delegate bool EnumProc(IntPtr hwnd, IntPtr lp);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr lp);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern int GetClassName(IntPtr h, StringBuilder sb, int max);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr LoadKeyboardLayout(string klid, uint flags);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr wp, IntPtr lp);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder sb, int max);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint vk, uint map);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern short VkKeyScan(char ch);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, IntPtr pid);
  [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
  [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a, uint b, bool attach);
  [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr h);

  public static void ForceForeground(IntPtr h) {
    // ALT-tap grants foreground activation rights to the caller
    keybd_event(0x12, 0, 0, UIntPtr.Zero);
    keybd_event(0x12, 0, 2, UIntPtr.Zero);
    IntPtr fg = GetForegroundWindow();
    uint fgThread = GetWindowThreadProcessId(fg, IntPtr.Zero);
    uint myThread = GetCurrentThreadId();
    if (fgThread != myThread) {
      AttachThreadInput(myThread, fgThread, true);
      BringWindowToTop(h);
      SetForegroundWindow(h);
      AttachThreadInput(myThread, fgThread, false);
    } else {
      SetForegroundWindow(h);
    }
  }
  public struct RECT { public int Left, Top, Right, Bottom; }
}
'@
[W32]::MakeDpiAware() | Out-Null

function Find-ImePopups([uint32]$procId) {
  $script:found = New-Object System.Collections.ArrayList
  $cb = [W32+EnumProc]{ param($h, $lp)
    try {
      [uint32]$pid2 = 0
      [void][W32]::GetWindowThreadProcessId($h, [ref]$pid2)
      if ($pid2 -eq $script:targetPid -and [W32]::IsWindowVisible($h)) {
        $sb = New-Object System.Text.StringBuilder 256
        [void][W32]::GetClassName($h, $sb, 256)
        if ($sb.ToString() -eq 'LibImeWindow') {
          $r = New-Object W32+RECT
          [void][W32]::GetWindowRect($h, [ref]$r)
          [void]$script:found.Add(@{ Hwnd = $h; Rect = $r; Class = $sb.ToString() })
        }
      }
    } catch {}
    return $true
  }
  [void][W32]::EnumWindows($cb, [IntPtr]::Zero)
  return $script:found
}

New-Item -ItemType Directory -Force $OutDir | Out-Null
$ts = Get-Date -Format 'HHmmss'

# 1) switch IME FIRST (global, focus-independent), then launch the target app
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class KB {
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  public static void WinSpace() {
    keybd_event(0x5B, 0, 0, UIntPtr.Zero);      // LWin down
    keybd_event(0x20, 0, 0, UIntPtr.Zero);      // Space down
    keybd_event(0x20, 0, 2, UIntPtr.Zero);      // Space up
    keybd_event(0x5B, 0, 2, UIntPtr.Zero);      // LWin up
  }
}
'@
for ($s = 0; $s -lt $ImeSwitches; $s++) {
  [KB]::WinSpace()
  Start-Sleep -Milliseconds 900
}
Write-Output ("ime switches: " + $ImeSwitches)

# 2) prepare the target app (fresh launch takes the foreground)
if ($Target -eq 'notepad') {
  Get-Process Notepad -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Milliseconds 500
  cmd /c start "" notepad
  Start-Sleep -Seconds 3
  $p = Get-Process Notepad | Select-Object -First 1
} else {
  Start-Process msedge 'about:blank' -ArgumentList '--new-window'
  Start-Sleep -Seconds 6
}
$p.Refresh()
$script:targetPid = [uint32]$p.Id
# enumerate ALL top-level windows of the target process, pick the visible titled one
$script:found = New-Object System.Collections.ArrayList
$cb = [W32+EnumProc]{ param($h, $lp)
  try {
    [uint32]$pid2 = 0
    [void][W32]::GetWindowThreadProcessId($h, [ref]$pid2)
    if ($pid2 -eq $script:targetPid) {
      $sb = New-Object System.Text.StringBuilder 256
      [void][W32]::GetClassName($h, $sb, 256)
      $tb = New-Object System.Text.StringBuilder 256
      [void][W32]::GetWindowText($h, $tb, 256)
      $r = New-Object W32+RECT
      [void][W32]::GetWindowRect($h, [ref]$r)
      $vis = [W32]::IsWindowVisible($h)
      Write-Host ("win: pid=$pid2 hwnd=0x{0:X} class='{1}' title='{2}' visible={3} rect=({4},{5})-({6},{7})" -f $h.ToInt64(), $sb.ToString(), $tb.ToString(), $vis, $r.Left, $r.Top, $r.Right, $r.Bottom)
      if ($vis -and $tb.ToString().Length -gt 0) { [void]$script:found.Add($h) }
    }
  } catch {}
  return $true
}
[void][W32]::EnumWindows($cb, [IntPtr]::Zero)
if ($script:found.Count -eq 0) { Write-Host "ERROR: no visible titled window for pid $($script:targetPid)"; exit 1 }
$hwnd = $script:found[0]
Write-Host ("target hwnd: 0x{0:X}" -f $hwnd.ToInt64())
$wsh = New-Object -ComObject WScript.Shell
for ($try = 0; $try -lt 4; $try++) {
  [W32]::ForceForeground($hwnd)
  Start-Sleep -Milliseconds 400
  $fg = [W32]::GetForegroundWindow()
  if ($fg -eq $hwnd) { break }
  # fallback: real click on the title bar (upper-left area of the window)
  $r0 = New-Object W32+RECT
  [void][W32]::GetWindowRect($hwnd, [ref]$r0)
  [void][W32]::SetCursorPos($r0.Left + 120, $r0.Top + 18)
  Start-Sleep -Milliseconds 150
  [W32]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
  [W32]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 500
}
$fg = [W32]::GetForegroundWindow()
$sb = New-Object System.Text.StringBuilder 256
[void][W32]::GetWindowText($fg, $sb, 256)
Write-Host ("foreground: hwnd=0x{0:X} title='{1}' (target=0x{2:X})" -f $fg.ToInt64(), $sb.ToString(), $hwnd.ToInt64())

# click into the editor area (center of the window) to focus the text control
$r = New-Object W32+RECT
[void][W32]::GetWindowRect($hwnd, [ref]$r)
$cx = ($r.Left + $r.Right) / 2; $cy = ($r.Top + $r.Bottom) / 2
[void][W32]::SetCursorPos([int]$cx, [int]$cy)
Start-Sleep -Milliseconds 200
[W32]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)  # left down
[W32]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)  # left up
Start-Sleep -Milliseconds 400

# 3) type pinyin with raw scan-code keystrokes (real keyboard path)
foreach ($ch in $Pinyin.ToCharArray()) {
  $vk = [W32]::VkKeyScan($ch)
  $scan = [W32]::MapVirtualKey(($vk -band 0xFF), 0)
  [W32]::keybd_event([byte]($vk -band 0xFF), [byte]$scan, 0, [UIntPtr]::Zero)
  [W32]::keybd_event([byte]($vk -band 0xFF), [byte]$scan, 2, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 120
}
Start-Sleep -Milliseconds 1200

# 3) capture our IME popups + a screen-context shot
$popups = Find-ImePopups $script:targetPid
Write-Output ("popups: " + $popups.Count)
$bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$ctxBmp = New-Object System.Drawing.Bitmap $bounds.Width, $bounds.Height
$g = [System.Drawing.Graphics]::FromImage($ctxBmp)
$g.CopyFromScreen(0, 0, 0, 0, $bounds.Size)
$g.Dispose()
$ctxPath = Join-Path $OutDir "$Target-context-$ts.png"
$ctxBmp.Save($ctxPath, [System.Drawing.Imaging.ImageFormat]::Png)
$ctxBmp.Dispose()
Write-Output "context shot: $ctxPath"

$i = 0
foreach ($pop in $popups) {
  $r = $pop.Rect
  $w = [Math]::Max(1, $r.Right - $r.Left); $h = [Math]::Max(1, $r.Bottom - $r.Top)
  Write-Output ("popup hwnd=0x{0:X} rect=({1},{2})-({3},{4}) size={5}x{6}" -f $pop.Hwnd.ToInt64(), $r.Left, $r.Top, $r.Right, $r.Bottom, $w, $h)
  $pad = 8
  $cx = [Math]::Max(0, $r.Left - $pad); $cy = [Math]::Max(0, $r.Top - $pad)
  $cw = [Math]::Min($bounds.Width - $cx, $w + $pad * 2); $ch = [Math]::Min($bounds.Height - $cy, $h + $pad * 2)
  $bmp = New-Object System.Drawing.Bitmap $cw, $ch
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($cx, $cy, 0, 0, (New-Object System.Drawing.Size $cw, $ch))
  $g.Dispose()
  $path = Join-Path $OutDir "$Target-popup$i-$ts.png"
  $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
  Write-Output "popup shot: $path"
  $i++
}
# 历史注记：原第 4 步 tail C:\Users\Public\lingxi\dpi-debug.log——该日志的
# DLL 写入点已随 DPI 修复战役（189b8bc）出清，无人再写，tail 段整删。
