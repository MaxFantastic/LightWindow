param(
    [Parameter(Mandatory=$true)][string]$Source,
    [string]$PrivateSource
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$brandRoot = Split-Path -Parent $PSScriptRoot
$assetRoot = Join-Path $brandRoot 'assets'
$publicRoot = Join-Path $brandRoot 'ui/public'
New-Item -ItemType Directory -Force -Path $assetRoot,$publicRoot | Out-Null
function Import-BrandVariant([string]$InputFile, [string]$OriginalName, [string]$Variant) {
    $originalPath = Join-Path $assetRoot $OriginalName
    if ((Resolve-Path -LiteralPath $InputFile).Path -ne $originalPath) {
        Copy-Item -LiteralPath $InputFile -Destination $originalPath
    }
    $original = [Drawing.Image]::FromFile($originalPath)
    try {
        $frames = @()
        foreach ($size in @(16,20,24,32,40,48,64,128,256)) {
            $bitmap = [Drawing.Bitmap]::new($size,$size,[Drawing.Imaging.PixelFormat]::Format32bppArgb)
            $graphics = [Drawing.Graphics]::FromImage($bitmap)
            $graphics.InterpolationMode = [Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
            $graphics.CompositingQuality = [Drawing.Drawing2D.CompositingQuality]::HighQuality
            $graphics.DrawImage($original,0,0,$size,$size)
            $graphics.Dispose()
            $stream = [IO.MemoryStream]::new()
            $bitmap.Save($stream,[Drawing.Imaging.ImageFormat]::Png)
            $frames += @{size=$size;bytes=$stream.ToArray()}
            if ($size -eq 128) { [IO.File]::WriteAllBytes((Join-Path $publicRoot "$Variant.png"),$stream.ToArray()) }
            $stream.Dispose()
            $bitmap.Dispose()
        }
        $output = [IO.File]::Create((Join-Path $assetRoot "$Variant.ico"))
        $writer = [IO.BinaryWriter]::new($output)
        try {
            $writer.Write([uint16]0); $writer.Write([uint16]1); $writer.Write([uint16]$frames.Count)
            $offset = 6 + 16 * $frames.Count
            foreach ($frame in $frames) {
                $dimension = if ($frame.size -eq 256) { 0 } else { $frame.size }
                $writer.Write([byte]$dimension); $writer.Write([byte]$dimension)
                $writer.Write([byte]0); $writer.Write([byte]0); $writer.Write([uint16]1); $writer.Write([uint16]32)
                $writer.Write([uint32]$frame.bytes.Length); $writer.Write([uint32]$offset)
                $offset += $frame.bytes.Length
            }
            foreach ($frame in $frames) { $writer.Write([byte[]]$frame.bytes) }
        } finally { $writer.Dispose(); $output.Dispose() }
    } finally { $original.Dispose() }
}

Import-BrandVariant $Source 'logo-original.png' 'lightwindow'
if ($PrivateSource) {
    Import-BrandVariant $PrivateSource 'logo-private-original.png' 'lightwindow-private'
}
