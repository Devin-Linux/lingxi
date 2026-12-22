# Generate lingxi icons: profile 灵 + mode 中/英 (PNG-in-ICO, transparent bg)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

function New-Png([int]$size, [string]$glyph, [System.Drawing.Color]$color, [string]$style, [string]$path) {
  $bmp = New-Object System.Drawing.Bitmap($size, $size)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.SmoothingMode = 'AntiAlias'
  $g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
  $g.Clear([System.Drawing.Color]::Transparent)
  # 字重按字形密度分配：笔画密的灵用常规，笔画疏的中/英用粗体——三枚观感同密度
  $fs = [System.Drawing.FontStyle]::Regular
  if ($style -eq 'Bold') { $fs = [System.Drawing.FontStyle]::Bold }
  $font = New-Object System.Drawing.Font('Microsoft YaHei', [float]($size * 1.0), $fs, [System.Drawing.GraphicsUnit]::Pixel)
  $sf = New-Object System.Drawing.StringFormat
  $sf.Alignment = [System.Drawing.StringAlignment]::Center
  $sf.LineAlignment = [System.Drawing.StringAlignment]::Center
  $rect = New-Object System.Drawing.RectangleF(0, 0, $size, $size)
  $brush = New-Object System.Drawing.SolidBrush($color)
  $g.DrawString($glyph, $font, $brush, $rect, $sf)
  $g.Dispose()
  $font.Dispose()
  $ms = New-Object System.IO.MemoryStream
  $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
  [System.IO.File]::WriteAllBytes($path, $ms.ToArray())
  $ms.Dispose()
}

function New-Ico([string]$glyph, [System.Drawing.Color]$color, [string]$style, [string]$out) {
  # 帧位=任务栏请求像素的常见命中点（物理 px = 32 逻辑 × 系统 DPI：96/120/
  # 144/192/240 → 32/40/48/64/80/96），帧全 = LoadImage 精确命中 1:1 不重采样；
  # 此前仅到 64，250% 屏请求 80px 会被放大 1.25x 发虚（12-21 主人问多屏/分辨率）
  $sizes = 16, 24, 32, 40, 48, 64, 80, 96, 128
  $pngs = @{}
  $tmp = Join-Path $env:TEMP ("lingxi_" + $glyph + "_" + $style + "_")
  foreach ($s in $sizes) {
    $p = $tmp + $s + ".png"
    New-Png $s $glyph $color $style $p
    $pngs[$s] = [System.IO.File]::ReadAllBytes($p)
    Remove-Item $p
  }
  $ms = New-Object System.IO.MemoryStream
  $bw = New-Object System.IO.BinaryWriter($ms)
  $bw.Write([uint16]0)
  $bw.Write([uint16]1)
  $bw.Write([uint16]$sizes.Count)
  $offset = 6 + 16 * $sizes.Count
  foreach ($s in $sizes) {
    $data = $pngs[$s]
    $b = $(if ($s -ge 256) { 0 } else { $s })
    $bw.Write([byte]$b)
    $bw.Write([byte]$b)
    $bw.Write([byte]0)
    $bw.Write([byte]0)
    $bw.Write([uint16]1)
    $bw.Write([uint16]32)
    $bw.Write([uint32]$data.Length)
    $bw.Write([uint32]$offset)
    $offset += $data.Length
  }
  foreach ($s in $sizes) { $bw.Write($pngs[$s]) }
  $bw.Flush()
  [System.IO.File]::WriteAllBytes($out, $ms.ToArray())
  $bw.Dispose()
  Write-Output ($out + " (" + (Get-Item $out).Length + " bytes)")
}

$dir = Join-Path $PSScriptRoot 'lingxi-module'
# 微软拼音同款：常规字重、白色字形、透明底（发虚真因是 DPI 放大，已在 C++ 层修复）
$white = [System.Drawing.Color]::FromArgb(255, 240, 240, 240)
New-Ico ([string][char]0x7075) $white 'Regular' (Join-Path $dir 'icon.ico')   # profile: ling2
New-Ico ([string][char]0x4E2D) $white 'Regular' (Join-Path $dir 'zhong.ico')  # chinese mode
New-Ico ([string][char]0x82F1) $white 'Regular' (Join-Path $dir 'ying.ico')   # english mode
