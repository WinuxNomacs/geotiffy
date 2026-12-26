# Shading in the real window: the project that make_shaded.py writes, whose photo is shaded with the heights below it in the panel
# "Style", then lit from several sides, then unshaded by removing the heights. Captures each step. Run from the repository root.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File)
. (Join-Path $PSScriptRoot 'drive-window.ps1')
# The name of a layer is also in the panel "Layers": the entry of the open list is the last one with it.
function Choose-Last($list,$entry){ $type=New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty,[Windows.Automation.ControlType]::ComboBox)
  $name=New-Object Windows.Automation.PropertyCondition($A::NameProperty,$list); $e=$w.FindFirst($T::Descendants,(New-Object Windows.Automation.AndCondition($type,$name)))
  if(-not $e){throw "no list: $list"}; ClickOn $e; Start-Sleep -Milliseconds 500
  $all=$w.FindAll($T::Descendants,(New-Object Windows.Automation.PropertyCondition($A::NameProperty,$entry)))
  if($all.Count -lt 2){throw "not in the list: $entry"}; ClickOn $all[$all.Count-1]; "chose $entry" }
$has={ param($name) [bool]$w.FindFirst($T::Descendants,(New-Object Windows.Automation.PropertyCondition($A::NameProperty,$name))) }
try {
  Start-Sleep -Seconds 3
  [Shot]::Save($h,"$Out\shade-plain.png")
  Press 'Layer photo'; Press 'Style of photo'; Start-Sleep 1
  Choose-Last 'Shade with:' 'heights'; Start-Sleep 3; [Shot]::Save($h,"$Out\shade-on.png")
  "strength shown: $(& $has 'Strength:')"
  Choose 'Light:' 'From several sides'; Start-Sleep 3; [Shot]::Save($h,"$Out\shade-several.png")
  Press 'More for heights'; Press 'Remove from the map'; Start-Sleep 3; [Shot]::Save($h,"$Out\shade-removed.png")
  "unshaded: $(& $has 'photo is no longer shaded: heights was removed.')"
  # The project has changed, so closing asks first.
  $p.CloseMainWindow()|Out-Null; Start-Sleep 1; Press 'Close without saving'
} catch { "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally {
  if($p.HasExited){ 'exit code 0x{0:X}' -f $p.ExitCode } else { Stop-It }
}
