$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$project = (Resolve-Path -LiteralPath "$PSScriptRoot/..").Path
$source = [Drawing.Bitmap]::new("$PSScriptRoot/emblem.jpg")
$tile = [Drawing.Bitmap]::new(128,128,[Drawing.Imaging.PixelFormat]::Format32bppArgb)
try {
    if ($source.Width -ne 240 -or $source.Height -ne 150) { throw 'Unexpected sprite layout' }
    # Import the 160px square centered on the supplied emblem, using white as the color key.
    # Box sampling keeps the existing linework at the 128px item atlas resolution.
    for ($y=0; $y -lt 128; $y++) {
        for ($x=0; $x -lt 128; $x++) {
            $r=0.0; $g=0.0; $b=0.0; $weight=0.0
            for ($j=0; $j -lt 5; $j++) {
                $v=[int][Math]::Floor(($y*5+$j)/4)-5
                if ($v -lt 0 -or $v -ge $source.Height) {continue}
                for ($i=0; $i -lt 5; $i++) {
                    $u=[int][Math]::Floor(($x*5+$i)/4)+38
                    $p=$source.GetPixel($u,$v)
                    $min=[Math]::Min([int]$p.R,[Math]::Min([int]$p.G,[int]$p.B))
                    $a=[Math]::Clamp((228-$min)/45.0,0.0,1.0)
                    $weight+=$a; $r+=$p.R*$a; $g+=$p.G*$a; $b+=$p.B*$a
                }
            }
            if ($weight -gt 1.5) {
                $tile.SetPixel($x,$y,[Drawing.Color]::FromArgb([int]($weight*255/25),[int]($r/$weight),[int]($g/$weight),[int]($b/$weight)))
            }
        }
    }
    $face = $tile.Clone([Drawing.Rectangle]::new(0,0,128,128),$tile.PixelFormat)
    $g = [Drawing.Graphics]::FromImage($tile)
    try {
        $g.Clear([Drawing.Color]::Transparent)
        $g.SmoothingMode = [Drawing.Drawing2D.SmoothingMode]::AntiAlias
        $g.InterpolationMode = [Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $g.TranslateTransform(10,118)
        $g.RotateTransform(-45)
        $g.FillRectangle([Drawing.Brushes]::MidnightBlue,0,-7,97,14)
        $g.FillRectangle([Drawing.Brushes]::MediumPurple,2,-5,95,10)
        $g.FillRectangle([Drawing.Brushes]::Lavender,2,-5,95,3)
        for ($i=6; $i -lt 86; $i+=13) {
            $points = [Drawing.Point[]]@([Drawing.Point]::new($i,-5),[Drawing.Point]::new(($i+6),-5),[Drawing.Point]::new($i,5),[Drawing.Point]::new(($i-6),5))
            $g.FillPolygon([Drawing.Brushes]::HotPink,$points)
        }
        $g.FillRectangle([Drawing.Brushes]::Gold,3,-6,4,12)
        $g.FillRectangle([Drawing.Brushes]::Gold,42,-7,5,14)
        $g.ResetTransform()
        $g.DrawImage($face,41,0,87,87)
    } finally { $g.Dispose(); $face.Dispose() }
    $tile.Save("$project/icon.png",[Drawing.Imaging.ImageFormat]::Png)
    Copy-Item -LiteralPath "$project/icon.png" -Destination "$project/assets/lolipickaxe/textures/item/loli_pickaxe.png" -Force
} finally {
    $tile.Dispose()
    $source.Dispose()
}
