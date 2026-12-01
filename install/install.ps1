param([string]$Wanted = 'latest')

$ErrorActionPreference = 'Stop'

$Package = '@pedromondek/better-claude-code-telegram'
$Repository = 'pedromondek/better-claude-code-telegram'
$BcctRegistry = $env:BCCT_INSTALL_REGISTRY
if (-not $BcctRegistry) { $BcctRegistry = 'https://registry.npmjs.org' }
$BcctReleases = $env:BCCT_INSTALL_RELEASES
if (-not $BcctReleases) { $BcctReleases = "https://github.com/$Repository/releases/download" }

$BcctCross = [char]0x2717
$BcctATilde = [char]0x00E3
$BcctAAcute = [char]0x00E1
$BcctIAcute = [char]0x00ED
$BcctFailure = 'bcct-install-failed'

$BcctLanguage = @($env:LC_ALL, $env:LC_MESSAGES, $env:LANG) | Where-Object { $_ } | Select-Object -First 1
if (-not $BcctLanguage) { $BcctLanguage = (Get-UICulture).Name }
$BcctPortuguese = $BcctLanguage -match '^pt[-_]BR'

function Stop-BcctInstall([string]$English, [string]$Portuguese) {
  $Message = $English
  if ($BcctPortuguese) { $Message = $Portuguese }
  [Console]::Error.WriteLine("$BcctCross $Message")
  throw $BcctFailure
}

function Get-BcctAsset {
  $Architecture = $env:PROCESSOR_ARCHITEW6432
  if (-not $Architecture) { $Architecture = $env:PROCESSOR_ARCHITECTURE }

  switch ($Architecture) {
    'AMD64' { return 'bcct-win32-x64.exe' }
    'ARM64' { return 'bcct-win32-arm64.exe' }
  }

  Stop-BcctInstall "bcct has no binary for Windows on $Architecture." "O bcct n$($BcctATilde)o tem bin$($BcctAAcute)rio para Windows em $Architecture."
}

function Get-BcctText([string]$Url) {
  try {
    return (New-Object System.Net.WebClient).DownloadString($Url)
  } catch {
    Stop-BcctInstall "Could not download $Url." "N$($BcctATilde)o foi poss$($BcctIAcute)vel baixar $Url."
  }
}

function Save-BcctFile([string]$Url, [string]$File) {
  try {
    (New-Object System.Net.WebClient).DownloadFile($Url, $File)
  } catch {
    Stop-BcctInstall "Could not download $Url." "N$($BcctATilde)o foi poss$($BcctIAcute)vel baixar $Url."
  }
}

function Get-BcctVersion([string]$Tag) {
  if ($Tag -match '^\d+\.\d+\.\d+') { return $Tag }

  $Tags = Get-BcctText "$BcctRegistry/-/package/$Package/dist-tags" | ConvertFrom-Json
  $Version = $Tags.$Tag
  if (-not $Version) {
    Stop-BcctInstall "npm has no $Tag tag for $Package." "O npm n$($BcctATilde)o tem a tag $Tag de $Package."
  }

  return $Version
}

function Get-BcctExpectedHash([string]$Checksums, [string]$Version, [string]$Asset) {
  foreach ($Line in ($Checksums -split "`n")) {
    $Fields = $Line.Trim() -split '\s+'
    if ($Fields.Count -ge 3 -and $Fields[0] -eq $Version -and $Fields[1] -eq $Asset) {
      return $Fields[2]
    }
  }

  Stop-BcctInstall "The checksums.txt of v$Version has no hash for $Asset." "O checksums.txt da v$Version n$($BcctATilde)o tem o hash de $Asset."
}

[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

$BcctCode = 0
$BcctFolder = Join-Path ([IO.Path]::GetTempPath()) ("bcct-install-" + [Guid]::NewGuid().ToString('N'))

try {
  $BcctAsset = Get-BcctAsset
  $BcctVersion = Get-BcctVersion $Wanted
  $BcctChecksums = Get-BcctText "$BcctReleases/v$BcctVersion/checksums.txt"
  $BcctExpected = Get-BcctExpectedHash $BcctChecksums $BcctVersion $BcctAsset

  New-Item -ItemType Directory -Path $BcctFolder | Out-Null
  $BcctBinary = Join-Path $BcctFolder 'bcct.exe'
  Save-BcctFile "$BcctReleases/v$BcctVersion/$BcctAsset" $BcctBinary

  $BcctActual = (Get-FileHash -Algorithm SHA256 -LiteralPath $BcctBinary).Hash.ToLowerInvariant()
  if ($BcctActual -ne $BcctExpected) {
    Stop-BcctInstall "$BcctAsset does not match the hash in checksums.txt (expected $BcctExpected, got $BcctActual); nothing was installed." "$BcctAsset n$($BcctATilde)o bate com o hash do checksums.txt (esperado $BcctExpected, veio $BcctActual); nada foi instalado."
  }

  if ([Environment]::OSVersion.Platform -ne 'Win32NT') { & chmod +x $BcctBinary }

  & $BcctBinary self-install $BcctBinary --sha256 $BcctExpected --from release
  $BcctCode = $LASTEXITCODE

  if ($BcctCode -eq 0) {
    & $BcctBinary setup
    $BcctCode = $LASTEXITCODE
  }
} catch {
  if ($_.Exception.Message -ne $BcctFailure) {
    [Console]::Error.WriteLine("$BcctCross $($_.Exception.Message)")
  }
  $BcctCode = 1
} finally {
  Remove-Item -LiteralPath $BcctFolder -Recurse -Force -ErrorAction SilentlyContinue
}

if ($PSCommandPath) { exit $BcctCode }
