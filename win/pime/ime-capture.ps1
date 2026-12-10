# Watch for visible LibImeWindow popups and capture screenshots while the user types.
# Runs for $Seconds, polls every 400ms, captures each popup when its rect changes.
param(
  [int]$Seconds = 90,
  [string]$OutDir = 'D:\dev\lingxi\win\pime\probe-out'
)
$ErrorActionPreference = 'Continue'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public class W32W {
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr ctx);
  public delegate bool EnumProc(IntPtr hwnd, IntPtr lp);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr lp);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern int GetClassName(IntPtr h, StringBuilder sb, int max);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  public struct RECT { public int Left, Top, Right, Bottom; }
}
'@
[W32W]::SetProcessDpiAwarenessContext([IntPtr](-4)) | Out-Null
New-Item -ItemType Directory -Force $OutDir | Out-Null

$seen = @{}
$deadline = (Get-Date).AddSeconds($Seconds)
$n = 0
Write-Host ("watching for LibImeWindow popups for ${Seconds}s ...")
while ((Get-Date) -lt $deadline) {
  $found = New-Object System.Collections.ArrayList
  $cb = [W32W+EnumProc]{ param($h, $lp)
    try {
      if ([W32W]::IsWindowVisible($h)) {
        $sb = New-Object System.Text.StringBuilder 64
        [void][W32W]::GetClassName($h, $sb, 64)
        if ($sb.ToString() -eq 'LibImeWindow') {
          $r = New-Object W32W+RECT
          [void][W32W]::GetWindowRect($h, [ref]$r)
          [void]$found.Add(@{ H = $h; L = $r.Left; T = $r.Top; R = $r.Right; B = $r.Bottom })
        }
      }
    } catch {}
    return $true
  }
  [void][W32W]::EnumWindows($cb, [IntPtr]::Zero)
  foreach ($f in $found) {
    $key = "$($f.H)_$($f.L)_$($f.T)_$($f.R)_$($f.B)"
    if (-not $seen.ContainsKey($key)) {
      $seen[$key] = 1
      $w = [Math]::Max(1, $f.R - $f.L); $hh = [Math]::Max(1, $f.B - $f.T)
      Write-Host ("popup hwnd=0x{0:X} rect=({1},{2})-({3},{4}) size={5}x{6}" -f $f.H.ToInt64(), $f.L, $f.T, $f.R, $f.B, $w, $hh)
      $pad = 10
      $cx = [Math]::Max(0, $f.L - $pad); $cy = [Math]::Max(0, $f.T - $pad)
      $cw = [Math]::Min(3400, $w + 2 * $pad); $ch = [Math]::Min(2200, $hh + 2 * $pad)
      $bmp = New-Object System.Drawing.Bitmap $cw, $ch
      $g = [System.Drawing.Graphics]::FromImage($bmp)
      $g.CopyFromScreen($cx, $cy, 0, 0, (New-Object System.Drawing.Size $cw, $ch))
      $g.Dispose()
      $n++
      $path = Join-Path $OutDir ("capture-{0:HHmmss}-{1}.png" -f (Get-Date), $n)
      $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
      $bmp.Dispose()
      Write-Host "saved: $path"
      # also grab one full-screen shot for context on first sighting
      if (-not $seen.ContainsKey('__ctx__')) {
        $seen['__ctx__'] = 1
        $bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
        $ctx = New-Object System.Drawing.Bitmap $bounds.Width, $bounds.Height
        $g2 = [System.Drawing.Graphics]::FromImage($ctx)
        $g2.CopyFromScreen(0, 0, 0, 0, $bounds.Size)
        $g2.Dispose()
        $ctxPath = Join-Path $OutDir ("ctx-{0:HHmmss}.png" -f (Get-Date))
        $ctx.Save($ctxPath, [System.Drawing.Imaging.ImageFormat]::Png)
        $ctx.Dispose()
        Write-Host "saved: $ctxPath"
      }
    }
  }
  Start-Sleep -Milliseconds 400
}
# 历史注记：末尾曾 tail dpi-debug.log——写入点已随 DPI 修复战役（189b8bc）
# 出清，无人再写，tail 段整删。
