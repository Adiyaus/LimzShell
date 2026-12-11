# LimzShell Project-Local Environment Activator
# Usage (dot-source): . .\use-env.ps1

$ProjectRoot = $PSScriptRoot

function Prepend-PathOnce {
    param([string]$Dir)
    if (-not (Test-Path $Dir)) { return }
    $resolved = (Resolve-Path $Dir).Path
    $entries = $env:PATH -split ';' | Where-Object { $_ -ne '' }
    if ($entries -notcontains $resolved) {
        $env:PATH = "$resolved;$env:PATH"
    }
}

$LocalNode = Join-Path $ProjectRoot ".toolchain\node"
if (Test-Path $LocalNode) {
    Prepend-PathOnce -Dir $LocalNode
}

$LocalRustup = Join-Path $ProjectRoot ".toolchain\rustup"
$LocalCargo = Join-Path $ProjectRoot ".toolchain\cargo"
if ((Test-Path $LocalRustup) -and (Test-Path $LocalCargo)) {
    $env:RUSTUP_HOME = (Resolve-Path $LocalRustup).Path
    $env:CARGO_HOME = (Resolve-Path $LocalCargo).Path
    Prepend-PathOnce -Dir (Join-Path $env:CARGO_HOME "bin")

    if ($env:SSL_CERT_FILE -and (Test-Path $env:SSL_CERT_FILE)) {
        if (-not $env:CARGO_HTTP_CAINFO) {
            $env:CARGO_HTTP_CAINFO = $env:SSL_CERT_FILE
        }
        if (-not $env:CARGO_HTTP_CHECK_REVOKE) {
            $env:CARGO_HTTP_CHECK_REVOKE = "false"
        }
    }
}

Write-Host "=== LimzShell Active Toolchain ===" -ForegroundColor Cyan
if (Get-Command node -ErrorAction SilentlyContinue) {
    Write-Host ("node  : {0} ({1})" -f (node -v), (Get-Command node).Source)
} else {
    Write-Host "node  : NOT FOUND" -ForegroundColor Red
}

if (Get-Command npm -ErrorAction SilentlyContinue) {
    Write-Host ("npm   : {0} ({1})" -f (npm -v), (Get-Command npm).Source)
} else {
    Write-Host "npm   : NOT FOUND" -ForegroundColor Red
}

if (Get-Command rustc -ErrorAction SilentlyContinue) {
    Write-Host ("rustc : {0} ({1})" -f (rustc --version), (Get-Command rustc).Source)
} else {
    Write-Host "rustc : NOT FOUND" -ForegroundColor Yellow
}

if (Get-Command cargo -ErrorAction SilentlyContinue) {
    Write-Host ("cargo : {0} ({1})" -f (cargo --version), (Get-Command cargo).Source)
} else {
    Write-Host "cargo : NOT FOUND" -ForegroundColor Yellow
}
