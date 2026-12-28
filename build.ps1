param([switch]$Distribution)
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
$oldPath = $env:PATH
$oldCargo = $env:CARGO_HOME
try {
    $local = Join-Path $env:LOCALAPPDATA 'MonoBuild'
    if (Test-Path "$local\toolchain\bin\cargo.exe") {
        $env:PATH = "$local\mingw64\bin;$local\toolchain\bin;$local\toolchain\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained;$oldPath"
        $env:CARGO_HOME = "$local\cargo"
    }
    $info = (rustc -vV) -join [Environment]::NewLine
    if ($info -notmatch 'host: x86_64-pc-windows-(gnu|msvc)') { throw 'Expected Windows x64 Rust toolchain' }
    $gnu = $Matches[1] -eq 'gnu'
    $features = @()
    if ($Distribution) { $features = @('--features', 'distribution') }
    cargo build @features --locked --release --target-dir target
    if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
    if ($gnu) {
        $loader = Get-ChildItem target\release\build -Filter WebView2Loader.dll -Recurse |
            Where-Object { $_.FullName -like '*\out\x64\WebView2Loader.dll' } |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if (!$loader) { throw 'Missing x64 WebView2Loader.dll' }
        Copy-Item -LiteralPath $loader.FullName -Destination target\release
    }
    cargo test @features --locked --release --target-dir target
    if ($LASTEXITCODE -ne 0) { throw 'Tests failed' }
    Write-Host "Mono is ready at $PSScriptRoot\target\release\Mono.exe"
} finally {
    $env:PATH = $oldPath
    $env:CARGO_HOME = $oldCargo
    Pop-Location
}
