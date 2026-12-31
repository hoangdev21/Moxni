#requires -Version 7.0
$ErrorActionPreference='Stop'
$root=Join-Path $env:LOCALAPPDATA 'Moxni\voice'
New-Item -ItemType Directory -Force -Path $root | Out-Null
function Get-VoiceAsset($url,$name,$hash) {
    $dest=Join-Path $root $name
    if ((Test-Path $dest) -and (Get-FileHash $dest).Hash -eq $hash){return}
    curl.exe -fsSL --retry 3 --connect-timeout 20 -C - -o "$dest.part" $url
    if ($LASTEXITCODE -ne 0){throw "Download interrupted. Run setup again to resume $name"}
    if ((Get-FileHash "$dest.part").Hash -ne $hash){
        Remove-Item -LiteralPath "$dest.part"
        throw "SHA-256 mismatch for $name"
    }
    Move-Item -LiteralPath "$dest.part" -Destination $dest -Force
    Write-Output "Verified $name"
}
Get-VoiceAsset 'https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip' 'whisper.zip' 'ecca07b277d943e9b9f4712856a144b857271a6b333104e511e1988e80db582b'
Get-VoiceAsset 'https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small-q5_1.bin' 'small.bin' 'ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb'

$zip=[IO.Compression.ZipFile]::OpenRead((Join-Path $root 'whisper.zip'))
try {
    foreach($entry in $zip.Entries) {
        if($entry.Name -notmatch '^(whisper-cli\.exe|whisper\.dll|ggml(-base|-cpu-(x64|alderlake|haswell))?\.dll)$'){continue}
        [IO.Compression.ZipFileExtensions]::ExtractToFile($entry,(Join-Path $root $entry.Name),$true)
    }
} finally {$zip.Dispose()}
& "$root/whisper-cli.exe" --help 2>&1 | Out-Null
if ($LASTEXITCODE -ne 0){throw 'Whisper runtime unavailable.'}

Remove-Item -LiteralPath "$root/whisper.zip"
Get-ChildItem $root -File | Measure-Object Length -Sum
