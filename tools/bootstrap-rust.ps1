param([ValidateSet('MSVC','PortableLLVM')][string]$Toolchain='MSVC')
$ErrorActionPreference='Stop'
$ProgressPreference='SilentlyContinue'
$root=Split-Path -Parent $PSScriptRoot
$toolRoot=Join-Path $root 'build/tools/rust'
New-Item -ItemType Directory -Force -Path $toolRoot | Out-Null
$installer=Join-Path $toolRoot 'rustup-init-1.28.2.exe'
$hash='CCBFD951D8024856043B3A0C3903A59F39937BCE8D3074768B0D3DA55F21E817'
if(-not (Test-Path -LiteralPath $installer) -or (Get-FileHash -LiteralPath $installer -Algorithm SHA256).Hash -ne $hash){
 Invoke-WebRequest -UseBasicParsing 'https://static.rust-lang.org/rustup/archive/1.28.2/x86_64-pc-windows-gnu/rustup-init.exe' -OutFile $installer
}
if((Get-FileHash -LiteralPath $installer -Algorithm SHA256).Hash -ne $hash){throw 'Rustup installer SHA-256 mismatch'}
$oldCargo=$env:CARGO_HOME;$oldRustup=$env:RUSTUP_HOME
try {
 $env:CARGO_HOME=Join-Path $toolRoot 'cargo'
 $env:RUSTUP_HOME=Join-Path $toolRoot 'rustup'
 $target=if($Toolchain -eq 'MSVC'){'x86_64-pc-windows-msvc'}else{'x86_64-pc-windows-gnullvm'}
 & $installer -y --no-modify-path --profile minimal --default-host $target --default-toolchain 1.93.1
 if($LASTEXITCODE -ne 0){throw 'Project-local Rust bootstrap failed'}
 & (Join-Path $env:CARGO_HOME 'bin/rustup.exe') component add rustfmt clippy --toolchain "1.93.1-$target"
 if($LASTEXITCODE -ne 0){throw 'Rust format/lint components unavailable'}
 Push-Location -LiteralPath $root
 try {
  & (Join-Path $env:CARGO_HOME 'bin/cargo.exe') fetch --locked --target $target
  if($LASTEXITCODE -ne 0){throw 'Pinned Rust dependencies unavailable'}
 } finally {Pop-Location}
 Write-Output "Rust 1.93.1 ($target) ready in build/tools/rust. System PATH and user profiles were not modified."
} finally {$env:CARGO_HOME=$oldCargo;$env:RUSTUP_HOME=$oldRustup}
