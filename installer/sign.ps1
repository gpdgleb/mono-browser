# Keep the update verification key stable across releases, even when Authenticode changes.
$releaseId = (Get-Content installer\local.thumbprint -Raw).Trim()
$releaseCert = Get-Item "Cert:\CurrentUser\My\$releaseId"
$signingId = if ($env:MONO_SIGN_THUMBPRINT) { $env:MONO_SIGN_THUMBPRINT } else { $releaseId }
$publisher = Get-Item "Cert:\CurrentUser\My\$signingId"
if (!$publisher.HasPrivateKey -or !$releaseCert.HasPrivateKey -or $publisher.NotAfter -lt (Get-Date)) {
    throw 'No usable signing key'
}
$rsa = [Security.Cryptography.X509Certificates.RSACertificateExtensions]::GetRSAPrivateKey($releaseCert)
function Set-MonoSignature([string]$File) {
    $options = @{Certificate=$publisher; FilePath=$File; HashAlgorithm='SHA256'}
    if ($env:MONO_TIMESTAMP_URL) { $options.TimestampServer=$env:MONO_TIMESTAMP_URL }
    Set-AuthenticodeSignature @options | Out-Null
    $result=Get-AuthenticodeSignature -FilePath $File
    if ($result.SignerCertificate.Thumbprint -ne $signingId -or ($signingId -ne $releaseId -and $result.Status -ne 'Valid')) {
        throw "Signing failed for $File"
    }
    Write-Host "$File signed by $signingId ($($result.Status))"
}
function New-MonoManifest([string]$Version) {
    $file = "Mono-Setup-$Version-x64.exe"
    $hash = (Get-FileHash $file -Algorithm SHA256).Hash
    $bytes = [Text.Encoding]::ASCII.GetBytes("Mono-x64|$Version|$hash")
    $signature = $rsa.SignData($bytes,[Security.Cryptography.HashAlgorithmName]::SHA256,[Security.Cryptography.RSASignaturePadding]::Pkcs1)
    "$Version|$hash|$([Convert]::ToBase64String($signature))" | Set-Content latest.txt -Encoding ascii
}
