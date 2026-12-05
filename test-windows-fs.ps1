#requires -Version 5.1
# PowerShell wrapper for scripts/test-windows-filesystems.ps1.
# All arguments are forwarded as-is.
$script = Join-Path $PSScriptRoot 'scripts\test-windows-filesystems.ps1'
if (-not (Test-Path -LiteralPath $script)) {
    Write-Error 'scripts\test-windows-filesystems.ps1 was not found.'
    exit 1
}
& $script @args
exit $LASTEXITCODE
