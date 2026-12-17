$ErrorActionPreference = "Continue"
Set-Location (Split-Path -Parent $PSScriptRoot)

cargo test --workspace --all-targets
exit $LASTEXITCODE
