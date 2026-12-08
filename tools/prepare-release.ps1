param([ValidateSet('PortableLLVM','MSVC')][string]$Toolchain='PortableLLVM')
# Explicit local release preparation; this script never commits, pushes, or publishes.
$ErrorActionPreference='Stop'
if($Toolchain -ne 'PortableLLVM'){throw 'The automated installer pipeline currently supports PortableLLVM single-config builds; MSVC packaging requires layout review'}
$root=Split-Path -Parent $PSScriptRoot
Push-Location -LiteralPath $root
try {
 if(git status --porcelain){throw 'Commit reviewed source first so validation can bind an exact source tree'}
 $commit=(git rev-parse HEAD).Trim();$tree=(git rev-parse 'HEAD^{tree}').Trim()
 & (Join-Path $PSScriptRoot 'build.ps1') -Toolchain $Toolchain -Configuration Release
 & (Join-Path $PSScriptRoot 'build.ps1') -Toolchain $Toolchain -Configuration Debug
 $build=if($Toolchain -eq 'PortableLLVM'){'build\llvm-release'}else{'build\msvc'}
 $v=Get-Content -LiteralPath (Join-Path $build 'version.json') -Raw | ConvertFrom-Json
 & (Join-Path $PSScriptRoot 'bootstrap-inno.ps1')
 & (Join-Path $PSScriptRoot 'package.ps1') -BuildDirectory $build
 & (Join-Path $PSScriptRoot 'build-installer.ps1') -BuildDirectory $build
 $productionInstaller=Join-Path $root "build\release\PulseTrace-Setup-v$($v.version)-x64.exe"
 & (Join-Path $PSScriptRoot 'test-installer-wizard.ps1') -BuildDirectory $build -InstallerPath $productionInstaller
 # Lifecycle tests use a distinct AppId so a real registered installation and
 # its data are never replaced while exercising install/upgrade/uninstall.
 $validationAppId='{D0B0915F-3A96-45BF-90A4-E12BFB12C505}'
 $validationDirectory=Join-Path $root 'build\release\validation'
 & (Join-Path $PSScriptRoot 'build-installer.ps1') -BuildDirectory $build -OutputDirectory $validationDirectory -SetupAppId $validationAppId
 $validationInstaller=Join-Path $validationDirectory "PulseTrace-Setup-v$($v.version)-x64.exe"
 & (Join-Path $PSScriptRoot 'test-installer.ps1') -BuildDirectory $build -Language english -InstallerPath $validationInstaller -AppId $validationAppId
 & (Join-Path $PSScriptRoot 'test-installer.ps1') -BuildDirectory $build -Language chinesesimp -InstallerPath $validationInstaller -AppId $validationAppId
 & (Join-Path $PSScriptRoot 'test-legacy-layout.ps1') -BuildDirectory $build -InstallerPath $validationInstaller -AppId $validationAppId
 & (Join-Path $PSScriptRoot 'test-collector.ps1') -BuildDirectory $build -InstallerPath $validationInstaller -AppId $validationAppId
 & (Join-Path $PSScriptRoot 'test-package.ps1') -BuildDirectory $build
 if((git rev-parse HEAD).Trim() -ne $commit -or (git rev-parse 'HEAD^{tree}').Trim() -ne $tree -or (git status --porcelain)){throw 'Source changed while preparing release'}
 $zipName="PulseTrace-v$($v.version)-x64.zip";$setupName="PulseTrace-Setup-v$($v.version)-x64.exe"
 $zipHash=(Get-FileHash -LiteralPath (Join-Path $root "build\release\$zipName") -Algorithm SHA256).Hash.ToLower()
 $setupHash=(Get-FileHash -LiteralPath (Join-Path $root "build\release\$setupName") -Algorithm SHA256).Hash.ToLower()
 @("$zipHash  $zipName","$setupHash  $setupName") | Set-Content -LiteralPath (Join-Path $root 'build\release\SHA256SUMS.txt') -Encoding ASCII
 $artifacts=@{}
 foreach($name in @($zipName,"$zipName.sha256",$setupName,"$setupName.sha256",'SHA256SUMS.txt')){$artifacts[$name]=(Get-FileHash -LiteralPath (Join-Path $root "build\release\$name") -Algorithm SHA256).Hash.ToLower()}
 $result=@{Version=$v.version;SourceCommit=$commit;SourceTree=$tree;UncommittedWorkingTree=$false;ReleaseTestsPassed=$true;DebugTestsPassed=$true;InstallerTestsPassed=$true;CollectorTestsPassed=$true;Artifacts=$artifacts;RecordedUtc=[DateTime]::UtcNow.ToString('o')}
 $result | ConvertTo-Json -Depth 7 | Set-Content -LiteralPath (Join-Path $root "build\release\validation-v$($v.version).json") -Encoding UTF8
 Write-Output 'Local release preparation complete. Publishing remains a separate explicit operation.'
} finally {Pop-Location}
