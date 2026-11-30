# shiftbartest.ps1 - the shift-light bar on real 32-bit Direct3D 9 (shiftbartest.cs). Draws off-screen only.
# Run: C:\Windows\SysWOW64\WindowsPowerShell\v1.0\powershell.exe -NoProfile -ExecutionPolicy Bypass -File shiftbartest.ps1
param([string]$Dll = "D:\Projects Overflow\City Racing Work\rust\crdrive\target\i686-pc-windows-msvc\release\crdrive.dll")
if ([IntPtr]::Size -ne 4) { throw "run me with C:\Windows\SysWOW64\WindowsPowerShell\v1.0\powershell.exe" }
Add-Type -AssemblyName System.Windows.Forms
Add-Type -Path (Join-Path $PSScriptRoot "shiftbartest.cs") -ReferencedAssemblies System.Windows.Forms
$out = [ShiftBarTest]::Run($Dll)
Set-Content -Path (Join-Path $PSScriptRoot "shiftbartest_last.txt") -Value $out
