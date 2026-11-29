# icone.ps1: draws the « Lenses of Truth » icon (golden spectacles) in the style of the
# Longshot logo: three-quarter object, thick dark outline, shaded volumes, golden edges, launcher green, braided cord,
# white highlights. Original drawing (not the game's Sheikah eye). Writes assets\icone.png (256 px) and icone.ico (256 to 16 px,
# careful reductions of the large image). Usage: icone.ps1 [PREVIEW_OUTPUT.png]
param([string]$apercu = '')
Add-Type -AssemblyName System.Drawing
$dossier = Join-Path $PSScriptRoot '..\assets'
function C($hex, $a = 255) { $c = [System.Drawing.ColorTranslator]::FromHtml($hex); [System.Drawing.Color]::FromArgb($a, $c.R, $c.G, $c.B) }
function Pt($x, $y) { New-Object System.Drawing.PointF ([single]$x), ([single]$y) }
function Rect($x, $y, $l, $h) { New-Object System.Drawing.RectangleF ([single]$x), ([single]$y), ([single]$l), ([single]$h) }
function Degrade($r, $c1, $c2, $angle) { New-Object System.Drawing.Drawing2D.LinearGradientBrush $r, (C $c1), (C $c2), ([single]$angle) }
function Stylo($hex, $l, $a = 255) { $p = New-Object System.Drawing.Pen (C $hex $a), ([single]$l); $p.StartCap = 'Round'; $p.EndCap = 'Round'; $p.LineJoin = 'Round'; $p }
$NOIR = '#160d06'

function Verre($g, $cx, $cy, $r) {
    # dark outline, shaded golden rim, dark line, blue-green glass, stylised eye, highlights
    $g.FillEllipse((New-Object System.Drawing.SolidBrush (C $NOIR)), (Rect ($cx - $r - 9) ($cy - $r - 9) (2 * $r + 18) (2 * $r + 18)))
    $or = Rect ($cx - $r - 4) ($cy - $r - 4) (2 * $r + 8) (2 * $r + 8)
    $g.FillEllipse((Degrade $or '#fbe29a' '#a86f22' 55), $or)
    $g.DrawArc((Stylo '#fff3c4' 3 200), (Rect ($cx - $r - 1) ($cy - $r - 1) (2 * $r + 2) (2 * $r + 2)), 200, 70)
    $g.FillEllipse((New-Object System.Drawing.SolidBrush (C $NOIR)), (Rect ($cx - $r + 4) ($cy - $r + 4) (2 * $r - 8) (2 * $r - 8)))
    $v = Rect ($cx - $r + 7) ($cy - $r + 7) (2 * $r - 14) (2 * $r - 14)
    $chemin = New-Object System.Drawing.Drawing2D.GraphicsPath; $chemin.AddEllipse($v)
    $pg = New-Object System.Drawing.Drawing2D.PathGradientBrush $chemin
    $pg.CenterPoint = Pt ($cx - $r * 0.25) ($cy - $r * 0.3); $pg.CenterColor = C '#e6f8fb'; $pg.SurroundColors = @(C '#4c97ae')
    $g.FillEllipse($pg, $v)
    # eye: cream almond, brick iris, pupil, sparkle
    $ra = $r * 0.62
    $am = New-Object System.Drawing.Drawing2D.GraphicsPath
    $am.AddBezier((Pt ($cx - $ra) $cy), (Pt ($cx - $ra * 0.4) ($cy - $ra * 0.75)), (Pt ($cx + $ra * 0.4) ($cy - $ra * 0.75)), (Pt ($cx + $ra) $cy))
    $am.AddBezier((Pt ($cx + $ra) $cy), (Pt ($cx + $ra * 0.4) ($cy + $ra * 0.75)), (Pt ($cx - $ra * 0.4) ($cy + $ra * 0.75)), (Pt ($cx - $ra) $cy))
    $g.FillPath((New-Object System.Drawing.SolidBrush (C '#f6ead0' 235)), $am)
    $g.DrawPath((Stylo $NOIR ([math]::Max(2, $r * 0.07))), $am)
    $ri = $r * 0.27
    $ir = Rect ($cx - $ri) ($cy - $ri) (2 * $ri) (2 * $ri)
    $g.FillEllipse((Degrade $ir '#d9734c' '#7a3220' 90), $ir)
    $g.FillEllipse((New-Object System.Drawing.SolidBrush (C $NOIR)), (Rect ($cx - $ri * 0.45) ($cy - $ri * 0.45) ($ri * 0.9) ($ri * 0.9)))
    $g.FillEllipse((New-Object System.Drawing.SolidBrush (C '#ffffff' 230)), (Rect ($cx - $ri * 0.55) ($cy - $ri * 0.7) ($ri * 0.5) ($ri * 0.5)))
    # glass highlights
    $g.DrawArc((Stylo '#ffffff' ($r * 0.13) 200), (Rect ($cx - $r * 0.72) ($cy - $r * 0.72) ($r * 1.44) ($r * 1.44)), 200, 55)
    $g.FillEllipse((New-Object System.Drawing.SolidBrush (C '#ffffff' 210)), (Rect ($cx + $r * 0.35) ($cy + $r * 0.3) ($r * 0.16) ($r * 0.16)))
    # three golden rivets on the rim
    foreach ($a in 20, 140, 260) {
        $x = $cx + ($r + 0.5) * [math]::Cos($a * [math]::PI / 180); $y = $cy + ($r + 0.5) * [math]::Sin($a * [math]::PI / 180)
        $g.FillEllipse((New-Object System.Drawing.SolidBrush (C $NOIR)), (Rect ($x - 5.5) ($y - 5.5) 11 11))
        $g.FillEllipse((New-Object System.Drawing.SolidBrush (C '#fff0b8')), (Rect ($x - 3) ($y - 3) 6 6))
    }
}

function Dessiner {
    $n = 256
    $bmp = New-Object System.Drawing.Bitmap $n, $n, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'; $g.PixelOffsetMode = 'HighQuality'; $g.Clear([System.Drawing.Color]::Transparent)
    # the whole object slightly tilted, like the logo's Longshot
    $g.TranslateTransform(128, 128); $g.RotateTransform(-10); $g.TranslateTransform(-128, -146)

    # braided cord hanging from one arm to the other (behind)
    $cordon = New-Object System.Drawing.Drawing2D.GraphicsPath
    $cordon.AddBezier((Pt 16 96), (Pt 30 226), (Pt 226 226), (Pt 240 96))
    $g.DrawPath((Stylo $NOIR 15), $cordon)
    $g.DrawPath((Stylo '#b98a4e' 9), $cordon)
    $tresse = Stylo '#6e4a22' 3; $tresse.DashPattern = [single[]]@(1.6, 1.6)
    $g.DrawPath($tresse, $cordon)

    # green arms (golden edges and tips)
    foreach ($b in @(@(40, 112, 16, 96), @(216, 112, 240, 96))) {
        $g.DrawLine((Stylo $NOIR 17), (Pt $b[0] $b[1]), (Pt $b[2] $b[3]))
        $g.DrawLine((Stylo '#3f7a24' 10), (Pt $b[0] $b[1]), (Pt $b[2] $b[3]))
        $g.DrawLine((Stylo '#8fd05a' 3 220), (Pt $b[0] ($b[1] - 3)), (Pt $b[2] ($b[3] - 3)))
        $g.FillEllipse((New-Object System.Drawing.SolidBrush (C $NOIR)), (Rect ($b[2] - 10) ($b[3] - 10) 20 20))
        $e = Rect ($b[2] - 6.5) ($b[3] - 6.5) 13 13
        $g.FillEllipse((Degrade $e '#fbe29a' '#a86f22' 60), $e)
    }

    Verre $g 78 126 40
    Verre $g 178 126 40

    # green bridge arched over the lenses, two golden rings
    $pont = New-Object System.Drawing.Drawing2D.GraphicsPath
    $pont.AddBezier((Pt 108 104), (Pt 118 82), (Pt 138 82), (Pt 148 104))
    $g.DrawPath((Stylo $NOIR 22), $pont)
    $g.DrawPath((Stylo '#3f7a24' 14), $pont)
    $g.DrawPath((Stylo '#8fd05a' 4 200), $pont)
    # a golden stud at the top of the bridge
    $g.FillEllipse((New-Object System.Drawing.SolidBrush (C $NOIR)), (Rect 119 79 18 18))
    $e = Rect 122.5 82.5 11 11
    $g.FillEllipse((Degrade $e '#fbe29a' '#a86f22' 60), $e)
    $g.Dispose()
    $bmp
}

$grand = Dessiner
$tailles = 256, 64, 48, 32, 24, 16
$pngs = @{}
foreach ($t in $tailles) {
    $b = if ($t -eq 256) { $grand } else {
        $p = New-Object System.Drawing.Bitmap $t, $t, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
        $gp = [System.Drawing.Graphics]::FromImage($p); $gp.InterpolationMode = 'HighQualityBicubic'; $gp.SmoothingMode = 'AntiAlias'
        $gp.DrawImage($grand, 0, 0, $t, $t); $gp.Dispose(); $p }
    $m = New-Object System.IO.MemoryStream; $b.Save($m, [System.Drawing.Imaging.ImageFormat]::Png); $pngs[$t] = $m.ToArray()
}
if ($apercu) {
    # preview: the large image and its reductions, on the launcher's brown
    $a = New-Object System.Drawing.Bitmap 560, 300; $ga = [System.Drawing.Graphics]::FromImage($a); $ga.Clear((C '#211710'))
    $ga.DrawImage($grand, 16, 22, 256, 256); $x = 300
    foreach ($t in 64, 48, 32, 24, 16) { $ms = New-Object System.IO.MemoryStream (, $pngs[$t]); $i = [System.Drawing.Image]::FromStream($ms); $ga.DrawImage($i, $x, 150 - $t / 2, $t, $t); $x += $t + 18 }
    $ga.Dispose(); $a.Save($apercu, [System.Drawing.Imaging.ImageFormat]::Png); "aperçu : $apercu"; return
}
[System.IO.File]::WriteAllBytes("$dossier\icone.png", $pngs[256])
$f = New-Object System.IO.MemoryStream; $w = New-Object System.IO.BinaryWriter $f
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$tailles.Count)
$decalage = 6 + 16 * $tailles.Count
foreach ($t in $tailles) {
    $cote = if ($t -ge 256) { 0 } else { $t }
    $w.Write([byte]$cote); $w.Write([byte]$cote); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$pngs[$t].Length); $w.Write([uint32]$decalage); $decalage += $pngs[$t].Length
}
foreach ($t in $tailles) { $w.Write($pngs[$t]) }
$w.Flush(); [System.IO.File]::WriteAllBytes("$dossier\icone.ico", $f.ToArray())

# icone.res: the same icon as a Windows resource (.res format), which the linker puts in the .exe (build.rs); written
# here by hand so as to depend on no tool to download. A resource = 32-byte header (data size,
# header size, type, name, version, flags, language, version, characteristics), then the data aligned on 4.
$r = New-Object System.IO.MemoryStream; $rw = New-Object System.IO.BinaryWriter $r
function Ressource([uint16]$type, [uint16]$nom, [uint16]$drapeaux, [byte[]]$donnees) {
    $rw.Write([uint32]$donnees.Length); $rw.Write([uint32]32)
    $rw.Write([uint16]0xFFFF); $rw.Write($type); $rw.Write([uint16]0xFFFF); $rw.Write($nom)
    $rw.Write([uint32]0); $rw.Write($drapeaux); $rw.Write([uint16]0x0409); $rw.Write([uint32]0); $rw.Write([uint32]0)
    $rw.Write($donnees); while ($r.Length % 4) { $rw.Write([byte]0) }
}
$rw.Write([uint32]0); $rw.Write([uint32]32); $rw.Write([uint16]0xFFFF); $rw.Write([uint16]0); $rw.Write([uint16]0xFFFF); $rw.Write([uint16]0)
$rw.Write([uint32]0); $rw.Write([uint16]0); $rw.Write([uint16]0); $rw.Write([uint32]0); $rw.Write([uint32]0)   # empty opening resource
$id = 1
foreach ($t in $tailles) { Ressource 3 $id 0x1010 $pngs[$t]; $id++ }   # RT_ICON, one image per size
$g = New-Object System.IO.MemoryStream; $gw = New-Object System.IO.BinaryWriter $g   # RT_GROUP_ICON: the list of images
$gw.Write([uint16]0); $gw.Write([uint16]1); $gw.Write([uint16]$tailles.Count); $id = 1
foreach ($t in $tailles) {
    $cote = if ($t -ge 256) { 0 } else { $t }
    $gw.Write([byte]$cote); $gw.Write([byte]$cote); $gw.Write([byte]0); $gw.Write([byte]0)
    $gw.Write([uint16]1); $gw.Write([uint16]32); $gw.Write([uint32]$pngs[$t].Length); $gw.Write([uint16]$id); $id++
}
$gw.Flush(); Ressource 14 1 0x1030 $g.ToArray()
$rw.Flush(); [System.IO.File]::WriteAllBytes("$dossier\icone.res", $r.ToArray())
"icône : $dossier\icone.png, icone.ico et icone.res ($($tailles -join ', ') px)"
