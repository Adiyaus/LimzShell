$ErrorActionPreference = "Stop"

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Set-Location $repoRoot

. .\use-env.ps1

$version = "2.0.2"
$distDir = Join-Path $repoRoot "dist-v2"
$releaseDir = Join-Path $repoRoot "crates\target\release"

Write-Host "Building LimzShell v$version Native release binaries..."
cargo build --release --manifest-path crates/Cargo.toml -p limzshell-native -p limzshell-watchdog
if ($LASTEXITCODE -ne 0) {
    throw "Cargo release build failed with exit code $LASTEXITCODE."
}

$nativeExe = Join-Path $releaseDir "limzshell-native.exe"
$watchdogExe = Join-Path $releaseDir "limzshell-watchdog.exe"
if (-not (Test-Path -LiteralPath $nativeExe) -or -not (Test-Path -LiteralPath $watchdogExe)) {
    throw "Expected release binaries not found in $releaseDir."
}

New-Item -ItemType Directory -Path $distDir -Force | Out-Null

# 1. Portable ZIP package
$stagingDir = Join-Path $distDir "portable-staging"
if (Test-Path -LiteralPath $stagingDir) {
    Remove-Item -LiteralPath $stagingDir -Recurse -Force
}
New-Item -ItemType Directory -Path $stagingDir -Force | Out-Null

Copy-Item -LiteralPath $nativeExe -Destination $stagingDir
Copy-Item -LiteralPath $watchdogExe -Destination $stagingDir

$readmePortable = @"
LimzShell v$version Native (Portable x64)
=========================================

1. Extract both limzshell-native.exe and limzshell-watchdog.exe into the same folder.
2. Run limzshell-native.exe to start the shell (limzshell-watchdog.exe launches automatically).
3. Use the Windows System Tray icon or Ctrl+Alt+, to open Settings.
4. Use Tray -> Restore Taskbar & Quit or Ctrl+Alt+Q to exit cleanly.

Configuration is stored under %APPDATA%\LimzShell.
"@
Set-Content -LiteralPath (Join-Path $stagingDir "README-portable.txt") -Value $readmePortable -Encoding UTF8

$zipPath = Join-Path $distDir "LimzShell_${version}_x64_portable.zip"
if (Test-Path -LiteralPath $zipPath) {
    Remove-Item -LiteralPath $zipPath -Force
}
Compress-Archive -Path (Join-Path $stagingDir "*") -DestinationPath $zipPath -CompressionLevel Optimal
Remove-Item -LiteralPath $stagingDir -Recurse -Force
Write-Host "Created portable package: $zipPath"

# 2. NSIS Installer (when makensis is available)
$makensis = Get-Command makensis -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source
if (-not $makensis) {
    foreach ($candidate in @(
        "C:\Program Files (x86)\NSIS\makensis.exe",
        "C:\Program Files\NSIS\makensis.exe"
    )) {
        if (Test-Path -LiteralPath $candidate) {
            $makensis = $candidate
            break
        }
    }
}

$artifacts = @($zipPath)
if ($makensis) {
    $nsiScript = Join-Path $repoRoot "windows\installer\limzshell-v2.nsi"
    $setupOut = Join-Path $distDir "LimzShell_${version}_x64-setup.exe"
    Write-Host "Compiling NSIS installer via $makensis..."
    & $makensis "/DAPP_VERSION=$version" "/DOUT_FILE=$setupOut" $nsiScript
    if ($LASTEXITCODE -ne 0) {
        throw "makensis failed with exit code $LASTEXITCODE."
    }
    $artifacts += $setupOut
    Write-Host "Created NSIS installer: $setupOut"
} else {
    Write-Host "NOTE: makensis not found in PATH or standard NSIS directories. Skipped NSIS installer; portable ZIP was built cleanly."
}

# 3. SHA256SUMS.txt
$sumLines = foreach ($file in $artifacts) {
    $hash = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()
    $name = [System.IO.Path]::GetFileName($file)
    "$hash  $name"
}
$sumsPath = Join-Path $distDir "SHA256SUMS.txt"
[System.IO.File]::WriteAllLines($sumsPath, $sumLines, [System.Text.UTF8Encoding]::new($false))
Write-Host "Wrote checksums: $sumsPath"
Get-Content -LiteralPath $sumsPath
