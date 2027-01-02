# The upgrade from an earlier release: that release (-Old, its geotiffy.exe) sets the theme and the size in "Settings" and closes, then the program
# built here starts with the settings it left, on a project that the earlier release wrote (-File, as make_two.py does when the Python it runs in has that release's package).
# Expect both exit codes 0x0, the light theme and the larger size kept (upgrade-new.png, upgrade-settings.png), and the layers of the project.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File, [Parameter(Mandatory)][string]$Old)
$Program=$Old
. (Join-Path $PSScriptRoot 'drive-window.ps1')
try {
  Start-Sleep -Seconds 3
  $null=Press 'File'; $null=Press 'Settings'; Start-Sleep 1
  Choose 'Theme:' 'Light'; Start-Sleep 1; Choose 'Size:' '125 %'; Start-Sleep 1; $null=Press 'Close'; Start-Sleep 1
  [Shot]::Save($h,"$Out\upgrade-old.png")
  $p.CloseMainWindow()|Out-Null; if(-not $p.WaitForExit(6000)){ throw 'the earlier release did not close' }; 'earlier release: exit code 0x{0:X}' -f $p.ExitCode
  $p=Start-Process (Join-Path $PWD 'target\release\geotiffy.exe') -ArgumentList "`"$File`"" -PassThru; $null=$p.Handle; [Shot]::Program=$p.Id
  for($i=0;$i -lt 200 -and $p.MainWindowTitle -ne 'Geotiffy';$i++){ Start-Sleep -Milliseconds 50; $p.Refresh() }
  $h=$p.MainWindowHandle; $w=$A::FromHandle($h); Start-Sleep 4; [Shot]::Save($h,"$Out\upgrade-new.png")
  $null=Press 'File'; $null=Press 'Settings'; Start-Sleep 1; [Shot]::Save($h,"$Out\upgrade-settings.png"); $null=Press 'Close'
  $null=Press 'File'; $null=Press 'Save project'; Start-Sleep 2
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
