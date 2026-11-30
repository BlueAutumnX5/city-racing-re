# reverbbursts.ps1 - (1) does the I3DL2 reverb ring on when its buffer plays silence, (2) listening: throttle bursts
# plain vs tunnel (2026-11-22). AUDIBLE, ~21 s. Default the Uber (E08) at ~6000 rpm (37200 Hz). 32-bit PowerShell:
#   C:\Windows\SysWOW64\WindowsPowerShell\v1.0\powershell.exe -NoProfile -ExecutionPolicy Bypass -File reverbbursts.ps1
param([string]$File = "E08.wav", [int]$Freq = 37200,
      [string]$Audio = "D:\Projects Overflow\City Racing Work\extracted\SD\files\Data\Audio")
if ([IntPtr]::Size -ne 4) { throw "run me with C:\Windows\SysWOW64\WindowsPowerShell\v1.0\powershell.exe" }
Add-Type -Path (Join-Path $PSScriptRoot "reverbtest.cs")
$out = [ReverbTest]::Bursts($Audio, $File, $Freq)
Set-Content -Path (Join-Path $PSScriptRoot "reverbbursts_last.txt") -Value $out
