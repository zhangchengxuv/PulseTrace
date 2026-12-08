param([Parameter(Mandatory=$true)][string]$Executable)
$ErrorActionPreference='Stop'
$exe=(Resolve-Path -LiteralPath $Executable).Path
# Cargo changes PATH for test executables; verify the installed command without
# any Rust/LLVM DLL directories, with loader dialogs disabled and a deadline.
if(-not ('PulseTraceCollectorLoader' -as [type])){Add-Type -TypeDefinition @'
using System.Runtime.InteropServices;
public static class PulseTraceCollectorLoader {
 [DllImport("kernel32.dll")] public static extern uint SetErrorMode(uint mode);
}
'@
}
$previous=[PulseTraceCollectorLoader]::SetErrorMode(0x8003)
$process=$null
try{
 $start=[Diagnostics.ProcessStartInfo]::new()
 $start.FileName=$exe;$start.Arguments='--invalid-argument'
 $start.UseShellExecute=$false;$start.CreateNoWindow=$true;$start.ErrorDialog=$false
 $start.EnvironmentVariables['PATH']=Join-Path $env:SystemRoot 'System32'
 $process=[Diagnostics.Process]::Start($start)
 if(-not $process.WaitForExit(5000)){
  # This process was created here with a fixed invalid argument; it cannot start
  # a collector service or refer to the user's running PulseTrace installation.
  $process.Kill();$process.WaitForExit()
  throw 'Standalone collector did not reject invalid arguments before deadline'
 }
 if($process.ExitCode -ne 1){throw ('Collector loader failed outside Cargo: '+$process.ExitCode)}
 Write-Output 'Standalone collector starts without development-toolchain PATH and rejects invalid arguments.'
}finally{
 [void][PulseTraceCollectorLoader]::SetErrorMode($previous)
 if($process){$process.Dispose()}
}
