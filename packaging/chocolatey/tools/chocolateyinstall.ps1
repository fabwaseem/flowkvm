$ErrorActionPreference = 'Stop'
# Template: CI replaces __VERSION__ and __SHA256__ (see .github/workflows/publish.yml).
$packageArgs = @{
  packageName    = $env:ChocolateyPackageName
  fileType       = 'exe'
  url64bit       = 'https://github.com/fabwaseem/flowkvm/releases/download/v__VERSION__/FlowKVM___VERSION___x64-setup.exe'
  checksum64     = '__SHA256__'
  checksumType64 = 'sha256'
  # NSIS installer: /S = silent. FlowKVM installs for the current user.
  silentArgs     = '/S'
  validExitCodes = @(0)
  softwareName   = 'FlowKVM*'
}
Install-ChocolateyPackage @packageArgs
