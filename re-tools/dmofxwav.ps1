# dmofxwav.ps1 - SILENT: the I3DL2 DMO on an engine WAV at its own rate (2026-11-22, audio Stage 2). Nothing plays.
# The settings of reverbtunnel.ps1 (the player's approved test): room -1000, roomHF -400, HF ratio 0.7, refl -400,
# reverb -100, delays 0.025 / 0.042.
param([string]$Wav = "D:\Projects Overflow\City Racing Work\extracted\SD\files\Data\Audio\E08.wav",
      [string]$Decays = "1.8,3,5.06,6,10.12")
if ([IntPtr]::Size -ne 4) { throw "run me with C:\Windows\SysWOW64\WindowsPowerShell\v1.0\powershell.exe" }
Add-Type -Path (Join-Path $PSScriptRoot "dmofx.cs")
[DmoFx]::Room = -1000; [DmoFx]::RoomHF = -400; [DmoFx]::HFRatio = 0.7; [DmoFx]::Refl = -400; [DmoFx]::Reverb = -100
[DmoFx]::ReflDelay = 0.025; [DmoFx]::RevDelay = 0.042
$out = [DmoFx]::RunWav($Wav, $Decays)
Set-Content -Path (Join-Path $PSScriptRoot "dmofxwav_last.txt") -Value $out
