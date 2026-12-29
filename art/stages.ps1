# Draw a separate faceted crystal for each stage, with one pip per rank.
param([switch]$LegacyArt)
if (!$LegacyArt) {throw 'Legacy artwork only. Pass -LegacyArt to recreate previous textures.'}
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$folder = "$PSScriptRoot/../assets/lolipickaxe/textures/item"
$stages = @(
    @("starter_pickaxe","b1c5d9","506985"),
    @("emerald_pickaxe","57f4aa","108778"),
    @("inferno_pickaxe","ffbd48","dd3b27"),
    @("astral_pickaxe","f49bff","774fd2")
)
function Paint-Tile([int]$x,[int]$y,[string]$rgb) {
    $image.SetPixel($x,$y,[Drawing.ColorTranslator]::FromHtml("#$rgb"))
}
for ($rank=1; $rank -le 4; $rank++) {
    $id,$light,$shade = $stages[$rank-1]
    $image = [Drawing.Bitmap]::new(32,32)
    try {
        for ($y=0;$y -lt 32;$y++) {
            for ($x=0;$x -lt 32;$x++) {
                $axis=$x+ $y-31
                $along=$x-$y
                if ($along -ge -25 -and $along -le 10 -and [Math]::Abs($axis) -le 3) {
                    $color = switch ($axis) {
                        -2 {'ffd89d'}
                        -1 {'f9b760'}
                        0 {'c77b54'}
                        1 {'995180'}
                        default {'271c42'}
                    }
                    if ($along -lt -21 -or ($along -ge -1 -and $along -le 1)) {$color=$shade}
                    Paint-Tile $x $y $color
                }
                $u = $x-21
                $v = $y-10
                $dist = [Math]::Sqrt($u*$u+$v*$v)
                if ($dist -gt 10) {continue}
                $color = if ($dist -gt 8.8) {'211537'}
                    elseif ($dist -gt 7) {if ($v -lt 0) {$light} else {$shade}}
                    elseif ([Math]::Abs($u)+[Math]::Abs($v) -le 5) {
                        if ($u -le 0 -and $v -le 0) {'fff7e0'} elseif ($u -gt $v) {$light} else {$shade}
                    } else {'342354'}
                Paint-Tile $x $y $color
            }
        }
        for ($n=0;$n -lt $rank;$n++) {
            Paint-Tile (15-3*$n) (16+3*$n) 'fff6c1'
            Paint-Tile (16-3*$n) (17+3*$n) $light
        }
        $image.Save("$folder/$id.png",[Drawing.Imaging.ImageFormat]::Png)
    } finally {$image.Dispose()}
}
