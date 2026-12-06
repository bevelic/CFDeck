$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$arguments = @('tauri', 'build', '--target', 'x86_64-pc-windows-msvc', '--bundles', 'msi,nsis', '--ci')
if ($env:CFDECK_RELEASE -eq 'true') {
    $tag = node scripts/release-version.mjs --tag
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
foreach ($path in @($msi[0].FullName, $exe[0].FullName, "$base/cfdeck.exe")) {
    if ((Get-AuthenticodeSignature -FilePath $path).Status -ne 'NotSigned') {
        throw 'Expected an unsigned Windows build.'
    }
}
New-Item -ItemType Directory -Path 'dist-release' | Out-Null
$version = $tag.TrimStart('v')
Copy-Item $msi[0].FullName "dist-release/CFDeck-$version-windows-x64.msi"
Copy-Item $exe[0].FullName "dist-release/CFDeck-$version-windows-x64.exe"
