$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$arguments = @('tauri', 'build', '--target', 'x86_64-pc-windows-msvc', '--bundles', 'msi,nsis', '--ci')
$cert = $null
$pfx = Join-Path $env:RUNNER_TEMP 'cfdeck-code-signing.pfx'
$override = Join-Path $env:RUNNER_TEMP 'cfdeck-windows-signing.json'
try {
    if ($env:CFDECK_SIGNED -eq 'true') {
        if (!$env:WINDOWS_CERTIFICATE_B64 -or !$env:WINDOWS_CERTIFICATE_PASSWORD) {
            throw 'Windows release requires WINDOWS_CERTIFICATE_B64 and WINDOWS_CERTIFICATE_PASSWORD.'
        }
        $tag = node scripts/release-version.mjs --tag
        [IO.File]::WriteAllBytes($pfx, [Convert]::FromBase64String($env:WINDOWS_CERTIFICATE_B64))
        $password = ConvertTo-SecureString $env:WINDOWS_CERTIFICATE_PASSWORD -AsPlainText -Force
        $certificates = @(Import-PfxCertificate -FilePath $pfx -CertStoreLocation 'Cert:\CurrentUser\My' -Password $password | Where-Object HasPrivateKey)
        if ($certificates.Count -ne 1) { throw 'The PFX must identify one signing certificate with a private key.' }
        $cert = $certificates[0]
        @{
            bundle = @{ windows = @{
                certificateThumbprint = $cert.Thumbprint
                digestAlgorithm = 'sha256'
                timestampUrl = 'http://timestamp.digicert.com'
                tsp = $true
            } }
        } | ConvertTo-Json -Depth 5 | Set-Content $override -Encoding utf8
        $arguments += @('--config', $override)
    } else {
        $tag = node scripts/release-version.mjs
    }
    & pnpm @arguments -- --locked
    $base = 'src-tauri/target/x86_64-pc-windows-msvc/release'
    $msi = @(Get-ChildItem "$base/bundle/msi" -Filter '*.msi' -File)
    $exe = @(Get-ChildItem "$base/bundle/nsis" -Filter '*.exe' -File)
    if ($msi.Count -ne 1 -or $exe.Count -ne 1) { throw 'Expected one x64 MSI and one NSIS installer.' }
    $binary = [IO.BinaryReader]::new([IO.File]::OpenRead("$base/cfdeck.exe"))
    try {
        if ($binary.ReadUInt16() -ne 0x5A4D) { throw 'Expected a Windows PE executable.' }
        $binary.BaseStream.Position = 0x3C
        $offset = $binary.ReadInt32()
        if ($offset -lt 64 -or $offset -gt $binary.BaseStream.Length - 6) { throw 'Invalid Windows PE header.' }
        $binary.BaseStream.Position = $offset
        if ($binary.ReadUInt32() -ne 0x4550 -or $binary.ReadUInt16() -ne 0x8664) {
            throw 'The Windows application is not x86-64.'
        }
    } finally {
        $binary.Dispose()
    }
    if ($cert) {
        foreach ($path in @($msi[0].FullName, $exe[0].FullName, "$base/cfdeck.exe")) {
            $signature = Get-AuthenticodeSignature -FilePath $path
            if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Thumbprint -ne $cert.Thumbprint -or !$signature.TimeStamperCertificate) {
                throw 'Windows executable or installer signature did not verify.'
            }
        }
    }
    New-Item -ItemType Directory -Path 'dist-release' | Out-Null
    $version = $tag.TrimStart('v')
    Copy-Item $msi[0].FullName "dist-release/CFDeck-$version-windows-x64.msi"
    Copy-Item $exe[0].FullName "dist-release/CFDeck-$version-windows-x64.exe"
} finally {
    if (Test-Path $pfx) { Remove-Item $pfx -Force }
    if (Test-Path $override) { Remove-Item $override -Force }
    if ($cert) { Remove-Item "Cert:\CurrentUser\My\$($cert.Thumbprint)" -Force }
}
