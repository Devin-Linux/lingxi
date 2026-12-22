# 生成配置编辑器图标 icon.ico：Win11 深色卡片风（与配置界面同款观感）
# 为何弃文字白描（旧版=gen-icon.ps1 同款逐尺寸栅格化）：白色细笔画透明底
# 在深色任务栏上发糊（2026-12-21 主人指认）。改为单张 1024 母图（深色圆角
# 卡片 + 灵字 Bold + accent 下划线，呼应配置窗页签下划线）一次绘成，再
# HighQualityBicubic 缩到各尺寸——小尺寸清晰度远好于逐尺寸文字栅格化。
# 用法：powershell -File gen-config-icon.ps1 （输出同目录 icon.ico）
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

$master = 1024
$sizes = 16, 24, 32, 40, 48, 64, 80, 96, 128, 256

$bmp = New-Object System.Drawing.Bitmap($master, $master)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.SmoothingMode = 'AntiAlias'
$g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
$g.Clear([System.Drawing.Color]::Transparent)

function New-RoundRect([System.Drawing.Rectangle]$rc, [int]$rad) {
  $p = New-Object System.Drawing.Drawing2D.GraphicsPath
  $p.AddArc($rc.X, $rc.Y, 2 * $rad, 2 * $rad, 180, 90)
  $p.AddArc($rc.Right - 2 * $rad, $rc.Y, 2 * $rad, 2 * $rad, 270, 90)
  $p.AddArc($rc.Right - 2 * $rad, $rc.Bottom - 2 * $rad, 2 * $rad, 2 * $rad, 0, 90)
  $p.AddArc($rc.X, $rc.Bottom - 2 * $rad, 2 * $rad, 2 * $rad, 90, 90)
  $p.CloseFigure()
  return $p
}

# 深色圆角卡片（上亮下暗微渐变，顶部高光内沿 + 外沿暗描边保浅色背景轮廓）
$m = 40; $r = 190
$card = New-Object System.Drawing.Rectangle($m, $m, ($master - 2 * $m), ($master - 2 * $m))
$path = New-RoundRect $card $r
$grad = New-Object System.Drawing.Drawing2D.LinearGradientBrush($card,
  [System.Drawing.Color]::FromArgb(255, 0x32, 0x32, 0x32),
  [System.Drawing.Color]::FromArgb(255, 0x17, 0x17, 0x17), 90)
$g.FillPath($grad, $path)
$penDark = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(90, 0, 0, 0), 10)
$g.DrawPath($penDark, $path)
$penHi = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(55, 255, 255, 255), 5)
$g.DrawPath($penHi, $path)
$penDark.Dispose(); $penHi.Dispose(); $grad.Dispose(); $path.Dispose()

# 灵字 Bold（白），重心略压上给下划线留位
$font = New-Object System.Drawing.Font('Microsoft YaHei', 600, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
$sf = New-Object System.Drawing.StringFormat
$sf.Alignment = [System.Drawing.StringAlignment]::Center
$sf.LineAlignment = [System.Drawing.StringAlignment]::Center
$gRect = New-Object System.Drawing.RectangleF(0, 65, $master, ($master - 190))
$brush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 0xF2, 0xF2, 0xF2))
$g.DrawString([string][char]0x7075, $font, $brush, $gRect, $sf)
$font.Dispose(); $brush.Dispose(); $sf.Dispose()

# accent 下划线（配置窗页签下划线同色 #4cc2ff 渐深）
$barW = 310; $barH = 30; $barR = 15
$barRect = New-Object System.Drawing.Rectangle((($master - $barW) / 2), 777, $barW, $barH)
$bpath = New-RoundRect $barRect $barR
$bg = New-Object System.Drawing.Drawing2D.LinearGradientBrush($barRect,
  [System.Drawing.Color]::FromArgb(255, 0x4c, 0xc2, 0xff),
  [System.Drawing.Color]::FromArgb(255, 0x26, 0x8f, 0xd8), 0)
$g.FillPath($bg, $bpath)
$bg.Dispose(); $bpath.Dispose()

# 母图预览（目检用，读完可删）
$bmp.Save("D:\dev\lingxi\win\llm-config\_icon_master.png", [System.Drawing.Imaging.ImageFormat]::Png)

# 高质量缩到各尺寸 → PNG 帧
$pngs = @{}
$tmp = Join-Path $env:TEMP "lingxi_cfgicon_"
foreach ($s in $sizes) {
  $small = New-Object System.Drawing.Bitmap($s, $s)
  $sg = [System.Drawing.Graphics]::FromImage($small)
  $sg.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
  $sg.SmoothingMode = 'AntiAlias'
  $sg.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
  $sg.DrawImage($bmp, (New-Object System.Drawing.Rectangle(0, 0, $s, $s)))
  $sg.Dispose()
  $p = $tmp + $s + ".png"
  $small.Save($p, [System.Drawing.Imaging.ImageFormat]::Png)
  $small.Dispose()
  $pngs[$s] = [System.IO.File]::ReadAllBytes($p)
  Remove-Item $p
}
# 64px 帧放大预览（目检小尺寸观感；从内存字节解，临时 png 已删）
$ms64 = New-Object System.IO.MemoryStream(, $pngs[64])
$img64 = [System.Drawing.Image]::FromStream($ms64)
$f64 = New-Object System.Drawing.Bitmap(256, 256)
$g64 = [System.Drawing.Graphics]::FromImage($f64)
$g64.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::NearestNeighbor
$g64.DrawImage($img64, 0, 0, 256, 256)
$g64.Dispose()
$f64.Save("D:\dev\lingxi\win\llm-config\_icon_64x4.png", [System.Drawing.Imaging.ImageFormat]::Png)
$f64.Dispose(); $img64.Dispose(); $ms64.Dispose()
$bmp.Dispose()

# PNG-in-ICO 装配（帧位=任务栏各 DPI 请求点；256 帧 bWidth=0 表示 256）
$out = Join-Path $PSScriptRoot "icon.ico"
$ms = New-Object System.IO.MemoryStream
$bw = New-Object System.IO.BinaryWriter($ms)
$bw.Write([uint16]0); $bw.Write([uint16]1); $bw.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
foreach ($s in $sizes) {
  $data = $pngs[$s]
  $b = $(if ($s -ge 256) { 0 } else { $s })
  $bw.Write([byte]$b); $bw.Write([byte]$b); $bw.Write([byte]0); $bw.Write([byte]0)
  $bw.Write([uint16]1); $bw.Write([uint16]32)
  $bw.Write([uint32]$data.Length); $bw.Write([uint32]$offset)
  $offset += $data.Length
}
foreach ($s in $sizes) { $bw.Write($pngs[$s]) }
$bw.Flush()
[System.IO.File]::WriteAllBytes($out, $ms.ToArray())
$bw.Dispose()
Write-Output ($out + " (" + (Get-Item $out).Length + " bytes)")
