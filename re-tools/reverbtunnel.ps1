# reverbtunnel.ps1 - a pitch-compensated tunnel reverb (2026-11-22): tail test, then bursts TUNNEL / PLAIN / TUNNEL.
# AUDIBLE, ~25 s. Default the Uber (E08) at ~6000 rpm (37200 Hz), a 3 s tunnel. 32-bit PowerShell:
#   C:\Windows\SysWOW64\WindowsPowerShell\v1.0\powershell.exe -NoProfile -ExecutionPolicy Bypass -File reverbtunnel.ps1
param([string]$File = "E08.wav", [int]$Freq = 37200, [single]$Decay = 3.0,
      [string]$Audio = "D:\Projects Overflow\City Racing Work\extracted\SD\files\Data\Audio")
if ([IntPtr]::Size -ne 4) { throw "run me with C:\Windows\SysWOW64\WindowsPowerShell\v1.0\powershell.exe" }
Add-Type -Path (Join-Path $PSScriptRoot "reverbtest.cs")
$out = [ReverbTest]::Bursts2($Audio, $File, $Freq, $Decay)
Set-Content -Path (Join-Path $PSScriptRoot "reverbtunnel_last.txt") -Value $out
