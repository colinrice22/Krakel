$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$fail = $false
$checked = 0

$rust = Get-ChildItem -Path (Join-Path $root "crates") -Recurse -Filter *.rs |
    Where-Object { $_.FullName -notmatch '\\(target|node_modules|\\.git)\\' }
foreach ($file in $rust) {
    $checked++
    $count = (Get-Content -LiteralPath $file.FullName).Count
    if ($count -ge 350) {
        Write-Host "FAIL line limit ($count >= 350): $($file.FullName)"
        $fail = $true
    }
}

$js = Get-ChildItem -Path $root -Recurse -File -ErrorAction SilentlyContinue |
    Where-Object {
        $_.FullName -notmatch '\\(target|node_modules|\\.git)\\' -and
        $_.Extension -in @(".js", ".jsx", ".ts", ".tsx", ".mjs", ".cjs", ".css")
    }
foreach ($file in $js) {
    Write-Host "FAIL JS/CSS build artifact in Rust workspace: $($file.FullName)"
    $fail = $true
}

$pure = @("krakel-model", "krakel-webapi", "krakel-lyrics", "krakel-sync", "krakel-local-index")
$forbidden = @("krakel-soloist", "krakel-ui", "krakel-os", "iced", "keyring", "windows", "windows-sys")
foreach ($crate in $pure) {
    $manifest = Join-Path $root "crates/$crate/Cargo.toml"
    if (-not (Test-Path $manifest)) {
        Write-Host "FAIL missing manifest: $manifest"
        $fail = $true
        continue
    }
    $text = Get-Content -Raw -LiteralPath $manifest
    foreach ($bad in $forbidden) {
        if ($text -match "(?m)^\s*$([regex]::Escape($bad))\s*=") {
            Write-Host "FAIL purity: $crate depends on forbidden '$bad'"
            $fail = $true
        }
    }
}

if ($fail) { exit 1 }
Write-Host "audit ok: $checked Rust files checked, all < 350 lines, pure crates clean, no JS/CSS"
