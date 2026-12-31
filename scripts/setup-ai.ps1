#requires -Version 7.0
param([switch]$KeepArchives)
$ErrorActionPreference='Stop'
$root=Join-Path $env:LOCALAPPDATA 'Moxni\ai'
New-Item -ItemType Directory -Force -Path $root | Out-Null
function Get-MoxniFile($url,$name,$hash) {
    $file=Join-Path $root $name
    if ((Test-Path $file) -and (Get-FileHash $file).Hash -eq $hash) {return}
    curl.exe -fsSL --retry 3 --retry-delay 3 --connect-timeout 30 -C - -o "$file.part" $url
    if ($LASTEXITCODE -ne 0){throw "Download interrupted, rerun setup to resume $name"}
    if ((Get-FileHash "$file.part").Hash -ne $hash) {
        Remove-Item -LiteralPath "$file.part"
        throw "SHA-256 mismatch for $name. Please retry."
    }
    Move-Item -LiteralPath "$file.part" -Destination $file -Force
    Write-Output "Verified $name"
}

function Install-MoxniRuntime($archive) {
    $folder=Join-Path $root 'bin'
    New-Item -ItemType Directory -Force -Path $folder | Out-Null
    $zip=[IO.Compression.ZipFile]::OpenRead((Join-Path $root $archive))
    try {
        foreach ($entry in $zip.Entries) {
            if($entry.Name -notmatch '^(llama-server\.exe|llama-server-impl\.dll|llama-common\.dll|llama\.dll|ggml(-base|-cuda|-cpu-(x64|alderlake|haswell))?\.dll|libomp\.dll|mtmd\.dll|LICENSE[-.\w]*|cu(blAS(Lt)?|dart)64_12\.dll)$'){continue}
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry,(Join-Path $folder $entry.Name),$true)
        }
    } finally {$zip.Dispose()}
}
$hf="https://huggingface.co/ggml-org/Qwen3-VL-2B-Instruct-GGUF/resolve/ea6a11058182570be6436b9a2e4ee7f7b49f908d"
Get-MoxniFile "$hf/mmproj-Qwen3-VL-2B-Instruct-Q8_0.gguf" 'vision.gguf' '69066c8f279ec85ff48ab4059f6ebba0d2932ca57667f2bbdac7d9805bca9e7b'
Get-MoxniFile "$hf/Qwen3-VL-2B-Instruct-Q8_0.gguf" 'model.gguf' 'b7802e29f71a9e5b5e3f83f613df898a2204342dcea71a231ea501d481813c39'
$bin=Join-Path $root 'bin'
if ((Test-Path "$bin/b13852.ready") -and (Test-Path "$bin/llama-server.exe") -and (Test-Path "$bin/ggml-cuda.dll") -and (Test-Path "$bin/cublas64_12.dll")) {return}
$base="https://github.com/ggml-org/llama.cpp/releases/download/b13852"
Get-MoxniFile "$base/llama-b13852-bin-win-cuda-12.4-x64.zip" 'llama.zip' '18aaf96afafe7ee07391a04960a06742634fd35abdbd1fdce3939cd8406a8a56'
Get-MoxniFile "$base/cudart-llama-bin-win-cuda-12.4-x64.zip" 'cudart.zip' '8c79a9b226de4b3cacfd1f83d24f962d0773be79f1e7b75c6af4ded7e32ae1d6'
Install-MoxniRuntime 'llama.zip'
Install-MoxniRuntime 'cudart.zip'
if (!(Test-Path "$bin/cublas64_12.dll")){throw 'Missing CUDA runtime'}
$devices = & "$bin/llama-server.exe" --list-devices 2>&1 | Out-String
if ($LASTEXITCODE -ne 0 -or $devices -notmatch 'CUDA0:'){throw "CUDA unavailable. $devices"}
$devices
Set-Content "$bin/b13852.ready" 'llama.cpp b13852 CUDA 12.4'
if (!$KeepArchives) {
    Remove-Item -LiteralPath "$root/llama.zip","$root/cudart.zip"
}
