# reverbtest.ps1 - DirectSound I3DL2 reverb test (2026-11-22). Plays AUDIBLY (~25 s, the game's E01 engine at -10 dB).
# Run in 32-bit Windows PowerShell (the game is 32-bit; same dsound.dll path as game.exe):
#   C:\Windows\SysWOW64\WindowsPowerShell\v1.0\powershell.exe -NoProfile -ExecutionPolicy Bypass -File reverbtest.ps1
param([string]$Audio = "D:\Projects Overflow\City Racing Work\extracted\SD\files\Data\Audio")
if ([IntPtr]::Size -ne 4) { throw "run me with C:\Windows\SysWOW64\WindowsPowerShell\v1.0\powershell.exe" }
Add-Type -Path (Join-Path $PSScriptRoot "reverbtest.cs")
$out = [ReverbTest]::Run($Audio)
Set-Content -Path (Join-Path $PSScriptRoot "reverbtest_last.txt") -Value $out
