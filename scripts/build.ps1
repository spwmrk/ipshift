# Builds the Tauri frontend, runs the Rust test suite, and writes dist\IPShift.exe.
$ErrorActionPreference = "Stop"
Set-Location (Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path))

if (-not (Test-Path ui\node_modules)) {
    npm --prefix ui ci
    if ($LASTEXITCODE -ne 0) { throw "npm ci failed" }
}
npm --prefix ui run build
if ($LASTEXITCODE -ne 0) { throw "Frontend build failed" }

cargo test --quiet
if ($LASTEXITCODE -ne 0) { throw "Tests failed" }
cargo build --release
if ($LASTEXITCODE -ne 0) { throw "Build failed" }

New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item target\release\IPShift.exe dist\IPShift.exe -Force
$exe = Get-Item dist\IPShift.exe
Write-Host "Output : $($exe.FullName)"
Write-Host "Size   : $([math]::Round($exe.Length / 1MB, 2)) MB"
Write-Host "SHA256 : $((Get-FileHash $exe -Algorithm SHA256).Hash)"
