param(
    [Parameter(Mandatory=$true)][ValidatePattern('^\d+\.\d+\.\d+-\d+$')][string]$Version,
    [string]$Binaries = 'target/release',
    [string]$Output = 'dist'
)
$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
Set-Location $root
New-Item -ItemType Directory -Force $Output | Out-Null
$stage = Join-Path $Output "Impress-$Version-windows-x64"
if (Test-Path $stage) { throw "Package staging directory already exists: $stage" }
New-Item -ItemType Directory $stage | Out-Null
foreach ($name in @('Impress.exe', 'impress-convert.exe')) {
    $source = Join-Path $Binaries $name
    $bytes = [IO.File]::ReadAllBytes((Resolve-Path $source))
    $pe = [BitConverter]::ToInt32($bytes, 0x3c)
    if ($bytes[0] -ne 0x4d -or $bytes[1] -ne 0x5a -or
        [BitConverter]::ToUInt32($bytes, $pe) -ne 0x4550 -or
        [BitConverter]::ToUInt16($bytes, $pe + 4) -ne 0x8664) { throw "Not an x64 Windows executable: $source" }
    Copy-Item $source $stage
}
# Include wx runtime DLLs if the selected native build emits shared libraries.
Get-ChildItem $Binaries -Filter '*.dll' -File | Copy-Item -Destination $stage
# App-local Microsoft redistributables make this ZIP usable without installing
# Visual Studio or relying on a preinstalled Visual C++ runtime.
$redist = Join-Path $env:VCToolsRedistDir 'x64'
$crt = Get-ChildItem $redist -Directory | Where-Object Name -Match '^Microsoft\.VC\d+\.CRT$' | Select-Object -First 1
if (-not $crt) { throw 'The Visual C++ x64 redistributable directory was not found' }
Get-ChildItem $crt.FullName -Filter '*.dll' -File | Copy-Item -Destination $stage
foreach ($name in @('LICENSE', 'README.md', 'HISTORY.md')) { Copy-Item $name $stage }
$licenses = Join-Path $stage 'licenses'
foreach ($folder in @('vendor', 'crates/gui/assets', 'crates/typography/tests/fixtures')) {
    Get-ChildItem $folder -Recurse -File | Where-Object Name -Match 'LICENSE|COPYRIGHT|COPYING|YARU_ICONS' | ForEach-Object {
        $relative = [IO.Path]::GetRelativePath($root, $_.FullName)
        $target = Join-Path $licenses $relative
        New-Item -ItemType Directory -Force (Split-Path $target -Parent) | Out-Null
        Copy-Item $_.FullName $target
    }
}
$archive = Join-Path $Output "Impress-$Version-windows-x64.zip"
Compress-Archive -Path $stage -DestinationPath $archive -CompressionLevel Optimal
$commit = git rev-parse HEAD
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$info = @{
    application_version = $Version
    source_commit = $commit
    target = 'x86_64-pc-windows-msvc'
    build_os = [Environment]::OSVersion.VersionString
    rust = (rustc --version)
    binaries = @{}
}
foreach ($name in @('Impress.exe', 'impress-convert.exe')) {
    $info.binaries[$name] = (Get-FileHash (Join-Path $stage $name) -Algorithm SHA256).Hash.ToLowerInvariant()
}
$info | ConvertTo-Json -Depth 6 | Set-Content (Join-Path $Output 'BUILD-INFO-windows.json') -Encoding utf8
Write-Output $archive
