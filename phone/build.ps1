[CmdletBinding()]
param([string]$Target = (Join-Path $PSScriptRoot 'target'))
$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath $PSScriptRoot
try {
    $cargo = (Get-Command cargo.exe -ErrorAction Stop).Source
    # Cargo progress uses stderr. Check its exit code even under Windows
    # PowerShell redirection, where a progress line can become a native error.
    $ErrorActionPreference = 'Continue'
    & $cargo test --all-targets --locked --target-dir $Target
    if ($LASTEXITCODE -ne 0) { throw 'PhoneSDK unit tests failed.' }
    & $cargo build --release --locked --target-dir $Target
    if ($LASTEXITCODE -ne 0) { throw 'PhoneSDK compilation failed.' }
    & rustc --edition 2021 --crate-type cdylib --cfg vise_adapter -O -D warnings src/native_notice.rs -o (Join-Path $Target 'release\MangoNotice.asi')
    if ($LASTEXITCODE -ne 0) { throw 'Optional VISE adapter compilation failed.' }
    $ErrorActionPreference = 'Stop'
    Get-FileHash -LiteralPath (Join-Path $Target 'release\MangoPhone.dll') -Algorithm SHA256
} finally {
    Pop-Location
}
