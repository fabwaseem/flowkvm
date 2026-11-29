$ErrorActionPreference = 'Stop'
$keys = Get-UninstallRegistryKey -SoftwareName 'FlowKVM*'
foreach ($key in $keys) {
  $uninstaller = ($key.UninstallString -replace '"', '')
  if ($uninstaller) {
    Uninstall-ChocolateyPackage -PackageName $env:ChocolateyPackageName -FileType 'exe' `
      -SilentArgs '/S' -File $uninstaller -ValidExitCodes @(0)
  }
}
