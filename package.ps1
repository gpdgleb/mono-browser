$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    & .\build.ps1
    $package = 'Mono-0.7.2-win64'
    New-Item -ItemType Directory -Force -Path $package | Out-Null
    $files = @('target\release\Mono.exe','README.md','GUIDE.md','ThirdParty.txt','memory.ps1','installer\LICENSE.txt','installer\NOTICE.txt','installer\Agreement.txt')
    if (Test-Path 'target\release\WebView2Loader.dll') {
        $files += 'target\release\WebView2Loader.dll'
    }
    Copy-Item -LiteralPath $files -Destination $package
    $packaged = foreach ($file in $files) {
        $dest = Join-Path $package (Split-Path $file -Leaf)
        if ((Get-FileHash -LiteralPath $dest).Hash -ne (Get-FileHash -LiteralPath $file).Hash) {
            throw "Checksum mismatch for $file"
        }
        $dest
    }
    Compress-Archive -LiteralPath $packaged -DestinationPath "$package.zip" -Force
    Write-Host "Ready: $PSScriptRoot\$package.zip"
} finally {
    Pop-Location
}
