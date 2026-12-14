<#
.SYNOPSIS
  Build and package Pubcraft for Windows (x64). Adapted from NoteCraft's.

.DESCRIPTION
  Writes to $env:DIST, or dist\windows:
    pubcraft-<version>-windows-x64.msi            installer for everyone on the computer (WiX v5)
    pubcraft-<version>-windows-x64-portable.zip   the same files, to unpack anywhere

  The C runtime is linked in, so neither needs the Visual C++ redistributable. sign.ps1 signs the
  programs and the installer when signing secrets are set, and says so when they are not.

  Needs Rust (MSVC toolchain), and WiX v5 with two extensions for the installer:
    dotnet tool install --global wix --version 5.0.2
    wix extension add -g WixToolset.UI.wixext/5.0.2
    wix extension add -g WixToolset.Util.wixext/5.0.2

.EXAMPLE
  pwsh packaging/windows/package.ps1
  pwsh packaging/windows/package.ps1 -ZipOnly      # no WiX needed
#>
param([switch] $SkipBuild, [switch] $ZipOnly)
$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$Target = 'x86_64-pc-windows-msvc'

function Invoke-Native([string] $What, [scriptblock] $Block) {
  Write-Host "==> $What"
  & $Block
  if ($LASTEXITCODE -ne 0) { throw "$What failed with exit code $LASTEXITCODE" }
}

# The version is kept in one place: [workspace.package] in Cargo.toml.
$Version = $null
$inPackage = $false
foreach ($line in Get-Content (Join-Path $Root 'Cargo.toml')) {
  if ($line -match '^\s*\[') { $inPackage = ($line.Trim() -eq '[workspace.package]'); continue }
  if ($inPackage -and $line -match '^\s*version\s*=\s*"([^"]+)"') { $Version = $Matches[1]; break }
}
if (-not $Version) { throw 'no version under [workspace.package] in Cargo.toml' }
# Windows Installer takes numbers only.
$MsiVersion = ($Version -split '-')[0]

$Dist = if ($env:DIST) { $env:DIST } else { Join-Path $Root 'dist\windows' }
$TargetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $Root 'target' }
New-Item -ItemType Directory -Force -Path $Dist | Out-Null
Write-Host "Pubcraft $Version for Windows x64"

if (-not $SkipBuild) {
  # For this target only, so that build scripts are left as they are.
  $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
  Push-Location $Root
  try { Invoke-Native 'cargo build' { cargo build --release --locked -p pubcraft -p pubcraft-cli --target $Target } }
  finally { Pop-Location }
}
$Bin = Join-Path $TargetDir "$Target\release"

# The window's program must be a GUI program (subsystem 2), or a console opens with it; the command
# line must be a console program (3), or its output goes nowhere. Both must be for x64.
foreach ($check in @(@('pubcraft.exe', 2), @('pubcraft-cli.exe', 3))) {
  $file = Join-Path $Bin $check[0]
  $bytes = [System.IO.File]::ReadAllBytes($file)
  $pe = [BitConverter]::ToInt32($bytes, 0x3C)
  $machine = [BitConverter]::ToUInt16($bytes, $pe + 4)
  $subsystem = [BitConverter]::ToUInt16($bytes, $pe + 0x5C)
  if ($machine -ne 0x8664) { throw "$($check[0]) is for machine 0x$('{0:X}' -f $machine), expected 0x8664" }
  if ($subsystem -ne $check[1]) { throw "$($check[0]) has subsystem $subsystem, expected $($check[1])" }
  $info = (Get-Item $file).VersionInfo
  if ($info.ProductName -ne 'Pubcraft') { throw "$($check[0]) has no version information: build.rs did not embed it" }
  Write-Host "ok $($check[0])"
}

# A new folder for each run, so nothing has to be cleared away first.
$Work = Join-Path $TargetDir "windows-package\$([guid]::NewGuid().ToString('N'))"
$Name = "pubcraft-$Version-windows-x64"
$Stage = Join-Path $Work "$Name-portable"
$Fonts = Join-Path $Stage 'licenses\fonts'
New-Item -ItemType Directory -Force -Path $Fonts | Out-Null
Copy-Item (Join-Path $Bin 'pubcraft.exe'), (Join-Path $Bin 'pubcraft-cli.exe') $Stage

# The texts that travel with every copy; packaging/stage-notices.sh does the same elsewhere.
Copy-Item (Join-Path $Root 'README.md'), (Join-Path $Root 'ATTRIBUTION.md') $Stage
Copy-Item (Join-Path $Root 'licenses\*.txt') (Join-Path $Stage 'licenses')
$own = @(Get-ChildItem $Root -File -Filter 'LICENSE*')
$own | ForEach-Object { Copy-Item $_.FullName (Join-Path $Stage 'licenses') }
$families = @(Get-ChildItem (Join-Path $Root 'crates\fonts\assets') -Directory)
if ($families.Count -eq 0) { throw 'no bundled fonts found' }
foreach ($family in $families) {
  Copy-Item (Join-Path $family.FullName 'OFL.txt') (Join-Path $Fonts "$($family.Name)-OFL.txt")
}

& (Join-Path $PSScriptRoot 'sign.ps1') (Join-Path $Stage 'pubcraft.exe') (Join-Path $Stage 'pubcraft-cli.exe')

# The programs in the package work: they say their version, and make a PDF.
$said = & (Join-Path $Stage 'pubcraft-cli.exe') --version
if ($said -ne "pubcraft-cli $Version") { throw "pubcraft-cli says '$said', expected version $Version" }
$try = Join-Path $Work 'try'
New-Item -ItemType Directory -Force -Path $try | Out-Null
Invoke-Native 'make a publication' { & (Join-Path $Stage 'pubcraft-cli.exe') new newsletter (Join-Path $try 'a.pubx') }
Invoke-Native 'export it' { & (Join-Path $Stage 'pubcraft-cli.exe') export (Join-Path $try 'a.pubx') (Join-Path $try 'a.pdf') }

$Zip = Join-Path $Dist "$Name-portable.zip"
Compress-Archive -Path $Stage -DestinationPath $Zip -Force
$Outputs = @($Zip)

if (-not $ZipOnly) {
  # The first page of the installer shows this text.
  function ConvertTo-Rtf([string] $Text) {
    $sb = [System.Text.StringBuilder]::new()
    foreach ($ch in $Text.ToCharArray()) {
      $c = [int] $ch
      if ($c -eq 0x5C -or $c -eq 0x7B -or $c -eq 0x7D) { [void] $sb.Append('\').Append($ch) }
      elseif ($c -gt 127) { [void] $sb.Append("\u$(if ($c -gt 32767) { $c - 65536 } else { $c })?") }
      else { [void] $sb.Append($ch) }
    }
    return $sb.ToString()
  }
  $paragraphs = @('\b Pubcraft\b0',
    (ConvertTo-Rtf 'An early version: keep a copy of every publication you care about. It comes without any warranty.'),
    (ConvertTo-Rtf 'Parts of it were made by others and keep their own licences. They are listed in ATTRIBUTION.md, and the licences are in the folder called licenses, both beside the program.'))
  foreach ($file in $own) {
    foreach ($para in ((Get-Content -Raw $file.FullName) -split '\r?\n\s*\r?\n')) {
      $joined = (($para -split '\r?\n') | ForEach-Object { $_.Trim() } | Where-Object { $_ }) -join ' '
      if ($joined) { $paragraphs += ConvertTo-Rtf $joined }
    }
  }
  $Rtf = Join-Path $Work 'notices.rtf'
  $text = '{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0\fswiss\fcharset0 Tahoma;}}\viewkind4\uc1\pard\sa120\f0\fs16 ' +
    ($paragraphs -join "\par`r`n") + "\par`r`n}`r`n"
  [System.IO.File]::WriteAllText($Rtf, $text, [System.Text.Encoding]::ASCII)

  $Msi = Join-Path $Work "$Name.msi"
  Invoke-Native 'wix build' {
    wix build (Join-Path $PSScriptRoot 'pubcraft.wxs') -arch x64 -ext WixToolset.UI.wixext -ext WixToolset.Util.wixext `
      -d "Version=$MsiVersion" -d "BinDir=$Stage" -d "IconPath=$(Join-Path $Root 'assets\app-icon\pubcraft.ico')" `
      -d "LicenseRtf=$Rtf" -o $Msi
  }
  & (Join-Path $PSScriptRoot 'sign.ps1') $Msi
  Copy-Item $Msi $Dist -Force
  $Outputs += Join-Path $Dist "$Name.msi"
}
Get-Item $Outputs | Format-Table Name, Length
