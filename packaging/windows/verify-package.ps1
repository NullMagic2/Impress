param([Parameter(Mandatory=$true)][string]$Version, [string]$Output = 'dist')
$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
Set-Location $root
$validation = Join-Path $Output 'validation'
New-Item -ItemType Directory -Force $validation | Out-Null
$work = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString())
New-Item -ItemType Directory $work | Out-Null
try {
    Expand-Archive (Join-Path $Output "Impress-$Version-windows-x64.zip") $work
    $package = Join-Path $work "Impress-$Version-windows-x64"
    foreach ($binary in (Get-ChildItem $package -File | Where-Object Extension -In '.exe', '.dll')) {
        $imports = & dumpbin /dependents $binary.FullName
        if ($LASTEXITCODE -ne 0) { throw "Cannot inspect imports of $($binary.Name)" }
        $imports | Set-Content (Join-Path $validation "$($binary.Name)-imports.txt")
        foreach ($line in $imports) {
            if ($line -match '^\s+([\w.-]+\.dll)\s*$') {
                $dll = $Matches[1]
                if ($dll -notmatch '^(api-ms-|ext-ms-)' -and
                    -not (Test-Path (Join-Path $package $dll)) -and
                    -not (Test-Path (Join-Path ([Environment]::SystemDirectory) $dll))) {
                    throw "Missing runtime dependency $dll for $($binary.Name)"
                }
            }
        }
    }
    $converter = Join-Path $package 'impress-convert.exe'
    & $converter --help 2>&1 | Set-Content (Join-Path $validation 'converter-help.txt')
    if ($LASTEXITCODE -ne 0) { throw 'Converter --help failed' }
    & $converter 'crates/docx/tests/fixtures/mixed.docx' (Join-Path $work 'roundtrip.impress')
    if ($LASTEXITCODE -ne 0) { throw 'DOCX import failed' }
    & $converter (Join-Path $work 'roundtrip.impress') (Join-Path $work 'roundtrip.docx')
    if ($LASTEXITCODE -ne 0) { throw 'DOCX export failed' }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::OpenRead((Join-Path $work 'roundtrip.docx'))
    try {
        $entry = $zip.GetEntry('word/document.xml')
        if (-not $entry) { throw 'DOCX round trip has no document part' }
        $reader = [IO.StreamReader]::new($entry.Open())
        try { [xml]$xml = $reader.ReadToEnd() } finally { $reader.Dispose() }
        if (-not $xml.GetElementsByTagName('t', 'http://schemas.openxmlformats.org/wordprocessingml/2006/main').Count) { throw 'DOCX round trip lost the text' }
    } finally { $zip.Dispose() }
    $env:LOCALAPPDATA = Join-Path $work 'settings'
    $env:APPDATA = Join-Path $work 'roaming-settings'
    $env:IMPRESS_RECOVERY_DIR = Join-Path $work 'recovery'
    $app = Start-Process (Join-Path $package 'Impress.exe') -WorkingDirectory $package -ArgumentList ('"' + (Join-Path $work 'roundtrip.docx') + '"') -PassThru
    try {
        $ready = $false
        for ($n = 0; $n -lt 60; $n++) {
            Start-Sleep -Milliseconds 500
            $app.Refresh()
            if ($app.HasExited) { throw "Impress exited during startup: $($app.ExitCode)" }
            if ($app.MainWindowHandle -ne 0 -and $app.Responding -and $app.MainWindowTitle -like '*roundtrip.docx*') { $ready = $true; break }
        }
        if (-not $ready) { throw 'The packaged GUI did not open the DOCX window' }
        $app.MainWindowTitle | Set-Content (Join-Path $validation 'window-title.txt')
    } finally {
        if (-not $app.HasExited) { Stop-Process -Id $app.Id -Force }
        if (-not $app.WaitForExit(10000)) { throw 'The GUI did not terminate after the startup check' }
        $app.Dispose()
    }
    'Passed: x64 executable headers, packaged runtime dependencies, converter, DOCX round trip and responsive native Windows GUI startup.' |
        Set-Content (Join-Path $validation 'RESULT.txt')
} finally {
    # Windows can briefly retain the executable mapping after termination.
    # Cleanup must not replace a meaningful verification error.
    for ($n = 0; $n -lt 10; $n++) {
        try { Remove-Item $work -Recurse -Force; break }
        catch {
            if ($n -eq 9) { Write-Warning "Temporary package cleanup deferred: $_" }
            else { Start-Sleep -Milliseconds 200 }
        }
    }
}
