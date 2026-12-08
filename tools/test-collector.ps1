param(
 [Parameter(Mandatory=$true)][string]$InstallerPath,
 [Parameter(Mandatory=$true)][string]$AppId,
 [string]$BuildDirectory='build\rust-release',
 [switch]$ElevatedWorker,
 [string]$FixturePath='',
 [string]$ExpectedInstallerSha=''
)
# Explicit opt-in lifecycle test. A single elevated worker controls only the
# distinct test installation; all capture probes run in the ordinary parent.
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$productionId='a9f4b18198ce426bae317112540cb549'
if($AppId -notmatch '^\{[0-9A-Fa-f-]{36}\}$'){throw 'Invalid isolated AppId'}
$id=$AppId.Trim('{}').Replace('-','').ToLowerInvariant()
if($id -eq $productionId){throw 'Collector test refuses the production AppId'}
$setup=(Resolve-Path -LiteralPath $InstallerPath).Path
$installerSha=(Get-FileHash -LiteralPath $setup -Algorithm SHA256).Hash.ToLowerInvariant()
$principal=[Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
$admin=$principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
$serviceName='PulseTraceCollector-'+$id
function Save-State([string]$Phase,[string]$ErrorText=''){
 @{phase=$Phase;error=$ErrorText} | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $FixturePath 'worker-state.json') -Encoding UTF8
}
function Read-State {
 $file=Join-Path $FixturePath 'worker-state.json'
 if(Test-Path -LiteralPath $file){try{return Get-Content -LiteralPath $file -Raw -Encoding UTF8 | ConvertFrom-Json}catch{}}
 return $null
}
function Await-State([string]$Phase,[Diagnostics.Process]$Worker){
 $deadline=[DateTime]::UtcNow.AddSeconds(100)
 while([DateTime]::UtcNow -lt $deadline){
  $state=Read-State
  if($state -and $state.phase -eq 'failed'){throw ('Elevated collector validation failed: '+$state.error)}
  if($state -and $state.phase -eq $Phase){return}
  if($Worker.HasExited){throw 'Collector validation worker exited early'}
  Start-Sleep -Milliseconds 200
 }
 throw ('Timed out waiting for collector phase '+$Phase)
}
if($ElevatedWorker){
 if(-not $admin){throw 'Elevated worker requires administrator token'}
 $FixturePath=[IO.Path]::GetFullPath($FixturePath)
 $buildRoot=[IO.Path]::GetFullPath((Join-Path $root 'build'))+'\'
 if(-not $FixturePath.StartsWith($buildRoot,[StringComparison]::OrdinalIgnoreCase) -or (Split-Path -Leaf $FixturePath) -notmatch '^collector-validation-[a-f0-9]{32}$'){throw 'Unsafe collector fixture path'}
 if($ExpectedInstallerSha -ne $installerSha){throw 'Installer changed before elevation'}
 $app=Join-Path $FixturePath 'Installed App'
 $installed=$false
 function Run-Setup {
  $arguments=@('/ALLUSERS','/NOLEGACYDETECT','/LANG=english','/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/TASKS=',('/DIR="'+$app+'"'),('/GROUP="PulseTrace Collector Validation '+$id+'"'),('/LOG="'+(Join-Path $FixturePath ('setup-'+[Guid]::NewGuid().ToString('N')+'.log'))+'"'))
  $p=Start-Process -FilePath $setup -ArgumentList $arguments -WindowStyle Hidden -PassThru -Wait
  if($p.ExitCode -ne 0){throw ('Collector installer failed: '+$p.ExitCode)}
 }
 try{
  if(Get-Service -Name $serviceName -ErrorAction SilentlyContinue){throw 'Test collector service already exists'}
  $protected=Join-Path ([Environment]::GetFolderPath('ProgramFiles')) ('PulseTrace Collector\'+$id)
  if(Test-Path -LiteralPath $protected){throw 'Test collector directory already exists'}
  Run-Setup
  $installed=$true
  if((Get-Service -Name $serviceName).Status -ne 'Running'){throw 'Installed collector is not running'}
  Save-State 'installed'
  $deadline=[DateTime]::UtcNow.AddMinutes(4)
  $upgraded=$false
  while([DateTime]::UtcNow -lt $deadline){
   $commandFile=Join-Path $FixturePath 'worker-command.txt'
   $command=if(Test-Path -LiteralPath $commandFile){(Get-Content -LiteralPath $commandFile -Raw).Trim()}else{''}
   if($command -eq 'upgrade' -and -not $upgraded){Run-Setup;$upgraded=$true;Save-State 'upgraded'}
   if($command -eq 'uninstall'){break}
   Start-Sleep -Milliseconds 200
  }
  if([DateTime]::UtcNow -ge $deadline){throw 'Ordinary collector validation did not finish'}
  $p=Start-Process -FilePath (Join-Path $app 'unins000.exe') -ArgumentList '/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART' -WindowStyle Hidden -PassThru -Wait
  if($p.ExitCode -ne 0){throw ('Collector uninstall failed: '+$p.ExitCode)}
  $installed=$false
  if(Get-Service -Name $serviceName -ErrorAction SilentlyContinue){throw 'Collector service remains after uninstall'}
  if(Test-Path -LiteralPath (Join-Path $protected 'PulseTraceCollector.exe')){throw 'Collector executable remains after uninstall'}
  Save-State 'complete'
 }catch{
  Save-State 'failed' $_.Exception.Message
  throw
 }finally{
  # Never remove a production registration or user directory. Retry only the
  # uninstaller belonging to this unique test fixture; preserve any failure.
  if(Test-Path -LiteralPath (Join-Path $app 'unins000.exe')){
   $cleanup=Start-Process -FilePath (Join-Path $app 'unins000.exe') -ArgumentList '/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART' -WindowStyle Hidden -PassThru -Wait
   @{cleanupExit=$cleanup.ExitCode} | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $FixturePath 'cleanup.json')
  }
 }
 exit
}
if($admin){throw 'Run the collector validation parent as an ordinary user; it elevates only its isolated installer worker'}
& (Join-Path $PSScriptRoot 'test-collector-binary.ps1') -Executable (Join-Path (Join-Path $root $BuildDirectory) 'PulseTraceCollector.exe')
if($FixturePath){throw 'FixturePath is reserved for the fixed elevated worker'}
$FixturePath=Join-Path $root ('build\collector-validation-'+[Guid]::NewGuid().ToString('N'))
$client=Join-Path $FixturePath 'client'
New-Item -ItemType Directory -Path $client -Force | Out-Null
foreach($file in @('application_traffic_probe.exe','physical_network_probe.exe')){Copy-Item -LiteralPath (Join-Path (Join-Path $root $BuildDirectory) $file) -Destination $client}
$arguments=@('-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass','-File',('"'+$PSCommandPath+'"'),'-InstallerPath',('"'+$setup+'"'),'-AppId',$AppId,'-ElevatedWorker','-FixturePath',('"'+$FixturePath+'"'),'-ExpectedInstallerSha',$installerSha)
$worker=Start-Process -FilePath (Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe') -ArgumentList $arguments -Verb RunAs -WindowStyle Hidden -PassThru
$report=@{success=$false;fixture=$FixturePath;installerSha256=$installerSha;ordinaryParent=$true;isolatedAppId=$AppId}
try{
 Await-State 'installed' $worker
 # Exercise the actual installer's marker encoding and CollectorId, not a
 # synthetic client configuration that could mask integration mistakes.
 Copy-Item -LiteralPath (Join-Path $FixturePath 'Installed App\installed.ini') -Destination (Join-Path $client 'installed.ini') -Force
 $helper=Join-Path ([Environment]::GetFolderPath('ProgramFiles')) ('PulseTrace Collector\'+$id+'\PulseTraceCollector.exe')
 if((Get-FileHash -LiteralPath $helper).Hash -ne (Get-FileHash -LiteralPath (Join-Path (Join-Path $root $BuildDirectory) 'PulseTraceCollector.exe')).Hash){throw 'Installed collector differs from the validated build'}
 $denied=$false
 try{$file=[IO.File]::Open($helper,[IO.FileMode]::Open,[IO.FileAccess]::Write,[IO.FileShare]::ReadWrite);$file.Dispose()}catch [UnauthorizedAccessException]{$denied=$true}
 if(-not $denied){throw 'Ordinary user can write collector executable'}
 $acl=Get-Acl -LiteralPath $helper
 if(-not $acl.AreAccessRulesProtected -or $acl.GetOwner([Security.Principal.SecurityIdentifier]).Value -ne 'S-1-5-32-544'){throw 'Collector ownership or DACL is not protected'}
 & node (Join-Path $PSScriptRoot 'test-collector-traffic.cjs') (Join-Path $client 'application_traffic_probe.exe') (Join-Path $FixturePath 'before-upgrade')
 if($LASTEXITCODE -ne 0){throw 'Ordinary process traffic collection failed'}
 & (Join-Path $client 'physical_network_probe.exe') --seconds 3 | Set-Content -LiteralPath (Join-Path $FixturePath 'physical-probe.json') -Encoding UTF8
 if($LASTEXITCODE -ne 0){throw 'Ordinary physical-interface probe failed'}
 $physical=Get-Content -LiteralPath (Join-Path $FixturePath 'physical-probe.json') -Raw -Encoding UTF8 | ConvertFrom-Json
 if($physical.status.protocol_capture.collector -ne 'service' -or $physical.status.protocol_capture.start_status -ne 0 -or $physical.status.protocol_capture.enable_status -ne 0){throw 'Ordinary NDIS provider collection failed'}
 'upgrade' | Set-Content -LiteralPath (Join-Path $FixturePath 'worker-command.txt') -Encoding ASCII
 Await-State 'upgraded' $worker
 Copy-Item -LiteralPath (Join-Path $FixturePath 'Installed App\installed.ini') -Destination (Join-Path $client 'installed.ini') -Force
 & node (Join-Path $PSScriptRoot 'test-collector-traffic.cjs') (Join-Path $client 'application_traffic_probe.exe') (Join-Path $FixturePath 'after-upgrade')
 if($LASTEXITCODE -ne 0){throw 'Collector upgrade broke ordinary capture'}
 $dataFile=Join-Path $FixturePath 'Installed App\data\config.json'
 $dataHash=(Get-FileHash -LiteralPath $dataFile).Hash
 'uninstall' | Set-Content -LiteralPath (Join-Path $FixturePath 'worker-command.txt') -Encoding ASCII
 Await-State 'complete' $worker
 if((Get-FileHash -LiteralPath $dataFile).Hash -ne $dataHash){throw 'Collector uninstall changed retained configuration'}
 $report.success=$true;$report.processTraffic=$true;$report.ndisProvider=$true;$report.protectedHelper=$true;$report.upgrade=$true;$report.uninstall=$true;$report.retainedData=$true
}finally{
 if(-not $report.success){'uninstall' | Set-Content -LiteralPath (Join-Path $FixturePath 'worker-command.txt') -Encoding ASCII}
 $report | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $FixturePath 'result.json') -Encoding UTF8
 Write-Output ('Collector validation: '+$FixturePath)
}
