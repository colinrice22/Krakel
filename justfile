set windows-shell := ["powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command"]

default: check

check:
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/check.ps1

test:
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/test.ps1

audit:
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/audit-lines.ps1

fmt:
    cargo fmt --all

spike1 *ARGS:
    cargo run -p krakel-daemon --bin spike1 -- {{ARGS}}

deploy-check:
    bash scripts/deploy-ubuntu.sh check
