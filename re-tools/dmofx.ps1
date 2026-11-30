# dmofx.ps1 - SILENT offline measurement of the I3DL2 reverb DMO (2026-11-22, audio Stage 2). Nothing plays.
#   C:\Windows\SysWOW64\WindowsPowerShell\v1.0\powershell.exe -NoProfile -ExecutionPolicy Bypass -File dmofx.ps1 [-Decays "0.5,1,2,4,6,10"]
param([string]$Decays = "0.3,0.6,1,2,3,4,6,8,10,12")
if ([IntPtr]::Size -ne 4) { throw "run me with C:\Windows\SysWOW64\WindowsPowerShell\v1.0\powershell.exe" }
Add-Type -Path (Join-Path $PSScriptRoot "dmofx.cs")
$out = [DmoFx]::Run($Decays)
Set-Content -Path (Join-Path $PSScriptRoot "dmofx_last.txt") -Value $out
