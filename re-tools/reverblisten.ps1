# reverblisten.ps1 - listening A/B of the I3DL2 reverb on an engine at a given pitch (2026-11-22). AUDIBLE, ~18 s.
# Default: the Uber (E08) at ~6000 rpm = 22050 x 1.687 = 37200 Hz. Run in 32-bit Windows PowerShell:
#   C:\Windows\SysWOW64\WindowsPowerShell\v1.0\powershell.exe -NoProfile -ExecutionPolicy Bypass -File reverblisten.ps1
param([string]$File = "E08.wav", [int]$Freq = 37200,
      [string]$Audio = "D:\Projects Overflow\City Racing Work\extracted\SD\files\Data\Audio")
if ([IntPtr]::Size -ne 4) { throw "run me with C:\Windows\SysWOW64\WindowsPowerShell\v1.0\powershell.exe" }
Add-Type -Path (Join-Path $PSScriptRoot "reverbtest.cs")
$out = [ReverbTest]::Listen($Audio, $File, $Freq)
Set-Content -Path (Join-Path $PSScriptRoot "reverblisten_last.txt") -Value $out
