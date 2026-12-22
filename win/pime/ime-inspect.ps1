# Inspect all LibImeWindow popups + host window awareness (no typing needed)
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public class W32E {
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  public delegate bool EnumProc(IntPtr h, IntPtr lp);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr lp);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern int GetClassName(IntPtr h, StringBuilder sb, int max);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern IntPtr GetWindowDpiAwarenessContext(IntPtr h);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  public struct RECT { public int Left, Top, Right, Bottom; }
}
'@
[W32E]::SetProcessDpiAwarenessContext([IntPtr](-4)) | Out-Null

$cb = [W32E+EnumProc]{ param($h, $lp)
  try {
    $sb = New-Object System.Text.StringBuilder 64
    [void][W32E]::GetClassName($h, $sb, 64)
    if ($sb.ToString() -eq 'LibImeWindow') {
      [uint32]$procId = 0
      [void][W32E]::GetWindowThreadProcessId($h, [ref]$procId)
      $proc = (Get-Process -Id $procId -ErrorAction SilentlyContinue).Name
      $r = New-Object W32E+RECT
      [void][W32E]::GetWindowRect($h, [ref]$r)
      $vis = [W32E]::IsWindowVisible($h)
      $dpi = [W32E]::GetDpiForWindow($h)
      $aw = [W32E]::GetWindowDpiAwarenessContext($h)
      Write-Host ("LibImeWindow pid={0} proc={1} visible={2} dpi={3} ctx=0x{4:X} rect=({5},{6})-({7},{8})" -f $procId, $proc, $vis, $dpi, $aw.ToInt64(), $r.Left, $r.Top, $r.Right, $r.Bottom)
    }
  } catch {}
  return $true
}
[void][W32E]::EnumWindows($cb, [IntPtr]::Zero)

Write-Host '--- host window awareness ---'
Get-Process Notepad, msedge -ErrorAction SilentlyContinue | ForEach-Object {
  $h = $_.MainWindowHandle
  if ($h -ne 0) {
    $dpi = [W32E]::GetDpiForWindow($h)
    $aw = [W32E]::GetWindowDpiAwarenessContext($h)
    Write-Host ("host {0} pid={1} dpi={2} ctx=0x{3:X}" -f $_.Name, $_.Id, $dpi, $aw.ToInt64())
  }
}
