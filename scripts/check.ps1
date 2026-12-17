$ErrorActionPreference = "Continue"
Set-Location (Split-Path -Parent $PSScriptRoot)

cargo fmt --all -- --check
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

cargo check --workspace --all-targets
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

cargo clippy --workspace --all-targets -- -D warnings
exit $LASTEXITCODE
