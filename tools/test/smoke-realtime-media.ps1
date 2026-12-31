param([string]$Ffmpeg = 'ffmpeg')
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$fixture = Join-Path ([System.IO.Path]::GetTempPath()) ('unify-h264-test-' + [guid]::NewGuid())
New-Item -ItemType Directory -Path $fixture | Out-Null
$source = Join-Path $fixture 'source.h264'
$received = Join-Path $fixture 'received.h264'
Push-Location $root
try {
    & $Ffmpeg -hide_banner -loglevel error -f lavfi -i 'testsrc2=size=320x240:rate=10' -t 2 -c:v libx264 -profile:v baseline -pix_fmt yuv420p -x264-params 'aud=1:keyint=10:min-keyint=10:scenecut=0:repeat-headers=1' -f h264 $source
    if ($LASTEXITCODE -ne 0) { throw 'Fixture encoding failed' }
    cargo run --locked -p unify-core --example realtime_media_smoke -- $source $received
    if ($LASTEXITCODE -ne 0) { throw 'Media transport test failed' }
    $sourceHash = Get-FileHash $source -Algorithm SHA256
    $receivedHash = Get-FileHash $received -Algorithm SHA256
    if ($sourceHash.Hash -ne $receivedHash.Hash) { throw 'Media transport hash mismatch' }
    $decoded = & $Ffmpeg -hide_banner -loglevel error -i $received -f framemd5 -
    if ($LASTEXITCODE -ne 0) { throw 'Received H.264 could not be decoded' }
    $frames = @($decoded | Where-Object { $_ -match '^\s*0,' }).Count
    if ($frames -ne 20) { throw "Expected 20 decoded frames, got $frames" }
    Write-Host "PASS: $frames decoded frames, SHA-256 $($receivedHash.Hash)"
} finally { Pop-Location; Write-Host "Synthetic media test fixtures: $fixture" }
