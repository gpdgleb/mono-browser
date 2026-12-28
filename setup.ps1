$ErrorActionPreference='Stop'
Push-Location $PSScriptRoot
try {
    & .\build.ps1 -Distribution
    $compiler = 'target\inno\tools\ISCC.exe'
    if (!(Test-Path $compiler)) {
        $url = 'https://api.nuget.org/v3-flatcontainer/tools.innosetup/6.7.3/tools.innosetup.6.7.3.nupkg'
        Invoke-WebRequest $url -OutFile target\inno673.zip
        if ((Get-FileHash target\inno673.zip).Hash -ne 'F780898E402FF80612CC8D9FCB8C6E02932BD1CB4C900FFDAA31F9341CFB49F4') {throw 'Inno Setup checksum failed'}
        New-Item -Force -Type Directory target\inno | Out-Null
        tar -xf target\inno673.zip -C target\inno tools
        if ($LASTEXITCODE) { throw 'Cannot extract Inno Setup' }
    }
    Add-Type -AssemblyName System.Drawing
    $dir = (Resolve-Path target).Path
    $icon = [Drawing.Icon]::ExtractAssociatedIcon("$dir\release\Mono.exe")
    $stream = [IO.File]::Create("$dir\mono.ico")
    $icon.Save($stream)
    $stream.Dispose()
    $icon.Dispose()
    foreach ($name in 'brand','small') {
        $height = if ($name -eq 'brand') {942} else {492}
        $bmp = [Drawing.Bitmap]::new(492,$height)
        $g = [Drawing.Graphics]::FromImage($bmp)
        $g.SmoothingMode = 'AntiAlias'
        $g.Clear([Drawing.Color]::FromArgb(20,20,20))
        $g.TranslateTransform(246,($height/2))
        if ($name -eq 'brand') {
            for ($r=174;$r -lt 600;$r+=17) {
                $pen = [Drawing.Pen]::new([Drawing.Color]::FromArgb([int](95-0.12*$r),255,255,255),2)
                $g.DrawEllipse($pen,-$r,-$r,2*$r,2*$r)
                $pen.Dispose()
            }
        } else { $g.ScaleTransform(1.75,1.75) }
        $g.RotateTransform(32)
        $g.FillEllipse([Drawing.Brushes]::White,-122,-122,244,244)
        $brush=[Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(20,20,20))
        foreach ($x in -91,-15,61) { $g.FillRectangle($brush,$x,-130,30,260) }
        $bmp.Save("$dir\$name.png",[Drawing.Imaging.ImageFormat]::Png)
        $brush.Dispose()
        $g.Dispose()
        $bmp.Dispose()
    }
    . .\installer\sign.ps1
    $source = (Get-Content installer\Updater.cs -Raw -Encoding utf8).Replace('PUBLIC_KEY_XML',$rsa.ToXmlString($false))
    $source | Set-Content target\Updater.cs -Encoding utf8BOM
    & "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe /platform:x64 /optimize+ /out:target\MonoUpdate.exe target\Updater.cs
    if ($LASTEXITCODE) {throw 'Updater compilation failed'}
    Set-MonoSignature target\release\Mono.exe
    Set-MonoSignature target\MonoUpdate.exe
    & $compiler /Q installer\Mono.iss
    if ($LASTEXITCODE) {throw 'Installer compilation failed'}
    Set-MonoSignature Mono-Setup-0.7.3-x64.exe
    New-MonoManifest '0.7.3'
    $rsa.Dispose()
} finally {
    Pop-Location
}
