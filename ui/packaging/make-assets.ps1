<#
.SYNOPSIS
    Draws BetterEventViewer's icon and writes every image the package and the executable need:
    the MSIX logos (Assets\*.png, at each scale and target size) and app.ico.

.DESCRIPTION
    The icon is drawn from code, so it is sharp at every size: a log sheet with an accent header
    and rows marked with the level colours (error, warning, information). Small sizes are drawn
    with fewer, thicker rows rather than scaled down.

    The images are kept in the source tree (Assets\ and app.ico); run this again after changing
    the drawing. package.ps1 runs it when the images are missing.
#>
[CmdletBinding()]
param([string]$OutDir)

$ErrorActionPreference = 'Stop'
# (Windows PowerShell does not set $PSScriptRoot for parameter defaults.)
if (-not $OutDir) { $OutDir = $PSScriptRoot }
Add-Type -AssemblyName System.Drawing

$assets = Join-Path $OutDir 'Assets'
New-Item -ItemType Directory -Force -Path $assets | Out-Null

function New-Color([string]$hex) { [System.Drawing.ColorTranslator]::FromHtml($hex) }

function New-RoundedRect([single]$x, [single]$y, [single]$w, [single]$h, [single]$r) {
    $p = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = [Math]::Min($r * 2, [Math]::Min($w, $h))
    if ($d -le 0.5) { $p.AddRectangle((New-Object System.Drawing.RectangleF $x, $y, $w, $h)); return $p }
    $p.AddArc($x, $y, $d, $d, 180, 90)
    $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    $p
}

# Draws the icon into a square of $size pixels at ($ox, $oy).
function Draw-Icon([System.Drawing.Graphics]$g, [single]$ox, [single]$oy, [single]$size) {
    $u = $size / 32.0                                   # one unit of the 32-unit design grid
    $snap = { param($v) if ($size -le 32) { [Math]::Round($v) } else { $v } }
    $small = $size -lt 24

    # The sheet, with a soft shadow at larger sizes.
    $sx = & $snap ($ox + 4 * $u); $sy = & $snap ($oy + 2.5 * $u)
    $sw = & $snap (24 * $u); $sh = & $snap (27 * $u)
    $radius = [Math]::Max(1, 3 * $u)
    if ($size -ge 48) {
        $shadow = New-RoundedRect ($sx + 0.6 * $u) ($sy + 1.0 * $u) $sw $sh $radius
        $g.FillPath((New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(60, 0, 0, 0))), $shadow)
    }
    $sheet = New-RoundedRect $sx $sy $sw $sh $radius
    $g.FillPath((New-Object System.Drawing.SolidBrush (New-Color '#FFFFFF')), $sheet)

    # The accent header, clipped to the sheet's rounded top.
    $header = [Math]::Max(2, (& $snap (6.5 * $u)))
    $state = $g.Save()
    $g.SetClip($sheet)
    $top = New-Object System.Drawing.Drawing2D.LinearGradientBrush (
        (New-Object System.Drawing.PointF $sx, $sy), (New-Object System.Drawing.PointF $sx, ($sy + $header)),
        (New-Color '#2B88D8'), (New-Color '#0F6CBD'))
    $g.FillRectangle($top, $sx, $sy, $sw, $header)
    $g.Restore($state)
    $pen = New-Object System.Drawing.Pen ((New-Color '#8A96A8'), [Math]::Max(1, 0.45 * $u))
    $g.DrawPath($pen, $sheet)

    # Rows: a level mark and a line of text.
    $rows = if ($small) { @('#D13438', '#0F6CBD') } else { @('#D13438', '#E8A200', '#0F6CBD') }
    $areaTop = $sy + $header + 2.5 * $u
    $areaBottom = $sy + $sh - 2.5 * $u
    $step = ($areaBottom - $areaTop) / $rows.Count
    $mark = if ($small) { [Math]::Max(3, [Math]::Round(5 * $u)) } else { 4.6 * $u }
    $lineW = if ($small) { [Math]::Max(1, [Math]::Round(2.2 * $u)) } else { 2.1 * $u }
    for ($i = 0; $i -lt $rows.Count; $i++) {
        $cy = $areaTop + $step * ($i + 0.5)
        $mx = & $snap ($sx + 3 * $u); $my = & $snap ($cy - $mark / 2)
        $brush = New-Object System.Drawing.SolidBrush (New-Color $rows[$i])
        if ($rows[$i] -eq '#E8A200') {
            $tri = @(
                (New-Object System.Drawing.PointF ($mx + $mark / 2), $my),
                (New-Object System.Drawing.PointF ($mx + $mark), ($my + $mark)),
                (New-Object System.Drawing.PointF $mx, ($my + $mark)))
            $g.FillPolygon($brush, $tri)
        } else {
            $g.FillEllipse($brush, $mx, $my, $mark, $mark)
        }
        $lx = & $snap ($mx + $mark + 2.5 * $u)
        $lw = (& $snap ($sx + $sw - 3 * $u)) - $lx
        if ($i -eq $rows.Count - 1 -and -not $small) { $lw *= 0.65 }
        $ly = & $snap ($cy - $lineW / 2)
        $line = New-RoundedRect $lx $ly $lw $lineW ($lineW / 2)
        $g.FillPath((New-Object System.Drawing.SolidBrush (New-Color '#9AA5B5')), $line)
    }
}

# An image of $width x $height with the icon at $iconSize, centred.
function New-Image([int]$width, [int]$height, [int]$iconSize) {
    $bmp = New-Object System.Drawing.Bitmap $width, $height, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.Clear([System.Drawing.Color]::Transparent)
    Draw-Icon $g ([Math]::Floor(($width - $iconSize) / 2)) ([Math]::Floor(($height - $iconSize) / 2)) $iconSize
    $g.Dispose()
    $bmp
}

function Save-Png($bmp, [string]$name) {
    $bmp.Save((Join-Path $assets $name), [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
}

$scales = @(100, 125, 150, 200, 400)

# Square44x44Logo: the app list, taskbar and title bar. Target sizes are used unscaled.
foreach ($s in $scales) { $px = [int][Math]::Round(44 * $s / 100); Save-Png (New-Image $px $px $px) "Square44x44Logo.scale-$s.png" }
foreach ($t in 16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 256) {
    foreach ($suffix in '', '_altform-unplated', '_altform-lightunplated') {
        Save-Png (New-Image $t $t $t) "Square44x44Logo.targetsize-$t$suffix.png"
    }
}
# Square150x150Logo: the medium tile, with the icon at about half its size.
foreach ($s in $scales) { $px = [int][Math]::Round(150 * $s / 100); Save-Png (New-Image $px $px ([int]($px * 0.5))) "Square150x150Logo.scale-$s.png" }
# StoreLogo: the package's own logo (installer, Settings > Apps).
foreach ($s in $scales) { $px = [int][Math]::Round(50 * $s / 100); Save-Png (New-Image $px $px $px) "StoreLogo.scale-$s.png" }

# app.ico for the executable: PNG-compressed entries at the sizes Windows asks for.
$sizes = 16, 20, 24, 32, 40, 48, 64, 256
$images = foreach ($t in $sizes) {
    $bmp = New-Image $t $t $t
    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
    , $ms.ToArray()
}
$ico = New-Object System.IO.MemoryStream
$w = New-Object System.IO.BinaryWriter $ico
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $t = $sizes[$i]; $dim = if ($t -ge 256) { 0 } else { $t }
    $w.Write([byte]$dim); $w.Write([byte]$dim); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([uint16]1); $w.Write([uint16]32)
    $w.Write([uint32]$images[$i].Length); $w.Write([uint32]$offset)
    $offset += $images[$i].Length
}
foreach ($img in $images) { $w.Write($img) }
$w.Flush()
[System.IO.File]::WriteAllBytes((Join-Path $OutDir 'app.ico'), $ico.ToArray())
$w.Dispose()

"Wrote $((Get-ChildItem $assets -Filter *.png).Count) images to $assets and app.ico"
