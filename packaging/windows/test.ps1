<#
.SYNOPSIS
  Install the MSI in dist\windows, use what it installed, and remove it again.

.DESCRIPTION
  Changes the computer it runs on (Program Files, the .pubx file type), so it is meant for CI. It
  needs to run as administrator.
#>
$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$Dist = if ($env:DIST) { $env:DIST } else { Join-Path $Root 'dist\windows' }
$msi = @(Get-ChildItem $Dist -Filter *.msi)
if ($msi.Count -ne 1) { throw "expected one MSI in $Dist, found $($msi.Count)" }
$log = Join-Path ([IO.Path]::GetTempPath()) 'pubcraft-msi.log'

function Invoke-Msi([string] $Verb) {
  $p = Start-Process msiexec -ArgumentList $Verb, "`"$($msi[0].FullName)`"", '/qn', '/norestart', '/l*v', "`"$log`"" -Wait -PassThru
  if ($p.ExitCode -ne 0) { Get-Content $log -Tail 60; throw "msiexec $Verb ended with $($p.ExitCode)" }
}

$home_ = Join-Path $env:ProgramFiles 'Pubcraft'
Invoke-Msi '/i'
foreach ($f in 'pubcraft.exe', 'pubcraft-cli.exe', 'ATTRIBUTION.md', 'licenses\NoteCraft-MIT.txt', 'licenses\fonts\carlito-OFL.txt') {
  if (-not (Test-Path (Join-Path $home_ $f))) { throw "not installed: $f" }
}
& (Join-Path $home_ 'pubcraft-cli.exe') --version
if ($LASTEXITCODE -ne 0) { throw 'the installed pubcraft-cli does not start' }
$kind = (Get-ItemProperty 'Registry::HKEY_CLASSES_ROOT\.pubx').'(default)'
if ($kind -ne 'Pubcraft.Publication') { throw ".pubx files belong to '$kind'" }
Invoke-Msi '/x'
if (Test-Path (Join-Path $home_ 'pubcraft.exe')) { throw 'removing it left pubcraft.exe behind' }
Write-Host "ok: $($msi[0].Name) installs, runs and leaves"
