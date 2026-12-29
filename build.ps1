$ErrorActionPreference = 'Stop'
$engine = (Resolve-Path -LiteralPath "$PSScriptRoot/../..").Path
$chain = (Resolve-Path -LiteralPath "$engine/../work/toolchain").Path
$env:RUSTUP_HOME = "$chain/rustup-home"
$env:CARGO_HOME = "$chain/cargo-home"
$env:CARGO_NET_OFFLINE = 'true'
$env:PATH = "$env:RUSTUP_HOME/toolchains/1.99.1-x86_64-pc-windows-msvc/bin;$env:SystemRoot/System32;$env:SystemRoot"
$cli = "$engine/target/fast/cargo-horizon-mod.exe"
Push-Location -LiteralPath $PSScriptRoot
try {
    & $cli horizon-mod build --wasm
    if ($LASTEXITCODE -ne 0) { throw 'Wasm build failed' }
    & $cli horizon-mod check target/horizon-mod/lolipickaxe.hmod --json
    if ($LASTEXITCODE -ne 0) { throw 'Package check failed' }
} finally {
    Pop-Location
}
