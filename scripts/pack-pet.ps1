# Package one small PNG for Windows' icon decoder. Preserve the full source asset.
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
$dir=Join-Path $PSScriptRoot '../assets'
$src=[Drawing.Image]::FromFile((Resolve-Path "$dir/moxni.png"))
$dst=[Drawing.Bitmap]::new(64,64)
$g=[Drawing.Graphics]::FromImage($dst)
try {
    $g.InterpolationMode='HighQualityBicubic'
    $g.PixelOffsetMode='HighQuality'
    $g.DrawImage($src,0,0,64,64)
    $dst.Save((Join-Path $dir 'pet64.png'),[Drawing.Imaging.ImageFormat]::Png)
} finally {
    $g.Dispose()
    $dst.Dispose()
    $src.Dispose()
}
