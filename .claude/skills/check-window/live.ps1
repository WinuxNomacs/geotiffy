# A live layer in the real window: the slope of the hills, worked out while the map is drawn, then a drawn outline of the hills raised
# in the panel "Edit", which the slope follows, and that taken back. Works on a copy of the file in $Out. Captures each step. Run from the
# repository root, with -File the hills that make_sample.py writes (see SKILL.md).
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File)
$copy=Join-Path (Resolve-Path $Out) 'live.tif'; Copy-Item $File $copy -Force; $File=$copy
. (Join-Path $PSScriptRoot 'drive-window.ps1')
$hash={ (Get-FileHash $copy).Hash }; $before=& $hash
$has={ param($name) [bool]$w.FindFirst($T::Descendants,(New-Object Windows.Automation.PropertyCondition($A::NameProperty,$name))) }
try {
  Start-Sleep -Seconds 2
  Press 'Layer live'; Press 'Analyse of live'; Choose 'Tool:' 'Terrain'; Choose 'Result:' 'A layer on the map'
  Press 'Add to the map'; Start-Sleep 4; [Shot]::Save($h,"$Out\live-slope.png")
  "live layer: $(& $has 'More for Slope of live'), worked out from: $(& $has 'Worked out from live')"
  Press 'Layer live'; Press 'Edit of live'; Start-Sleep 1
  Choose 'Change:' 'A drawn outline'; Click 800 450; Click 1200 450; Click 1200 750; Click 800 750; [Shot]::Key($h,0x0D)
  Start-Sleep 1; Enter-Number 'Value:' '5000'; Press 'Change the pixels'; Start-Sleep 3; [Shot]::Save($h,"$Out\live-edited.png")
  Press 'Undo'; Start-Sleep 3; [Shot]::Save($h,"$Out\live-undone.png")
  Press 'Layer Slope of live'; Press 'Make a file of Slope of live'; Start-Sleep 2; [Shot]::Save($h,"$Out\live-make.png")
  "file untouched: $((& $hash) -eq $before)"
} catch { "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally {
  if($p.HasExited){ 'exit code 0x{0:X}' -f $p.ExitCode } else { Stop-It }
}
