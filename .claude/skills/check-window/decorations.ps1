# Decorations in the real window: opens the file, turns on a title, a north arrow, a scale bar in imperial units, a grid in degrees with
# minutes and a note in the panel "Decorations", draws the grid as crosses, saves a picture, and puts the view in 3D. Captures each step.
# Run from the repository root. With -Warp it draws with WARP, the software renderer of Windows.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File, [switch]$Warp)
if ($Warp) { $env:WGPU_ADAPTER_NAME = 'Microsoft Basic Render Driver' }
. (Join-Path $PSScriptRoot 'drive-window.ps1')
# Puts a text into a field, as a screen reader would.
function Enter-Text($field,$text){ $type=New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty,[Windows.Automation.ControlType]::Edit)
  $name=New-Object Windows.Automation.PropertyCondition($A::NameProperty,$field); $both=New-Object Windows.Automation.AndCondition($type,$name)
  $e=$null; for($i=0;$i -lt 40 -and -not $e;$i++){ $e=$w.FindFirst($T::Descendants,$both); if(-not $e){Start-Sleep -Milliseconds 100} }
  if(-not $e){throw "no field: $field"}
  $e.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($text); Start-Sleep -Milliseconds 500; "entered $text" }
try {
  Start-Sleep -Seconds 3
  Press 'View'; Press 'Decorations'; [Shot]::Save($h, "$Out\decorations-panel.png")
  Press 'Title'; Enter-Text 'Text of the title' 'Hills'
  Press 'North arrow'
  Press 'Scale bar'; Choose 'Units of the scale bar' 'Imperial'
  Press 'Grid'; Choose 'System of the grid' 'Degrees'; Choose 'Degrees of the grid' 'With minutes and seconds'
  Press 'Note'; Enter-Text 'Text of the note' 'Made with Geotiffy'
  Start-Sleep 1; [Shot]::Save($h, "$Out\decorations.png")
  Press 'Crosses only'; Start-Sleep 1; [Shot]::Save($h, "$Out\decorations-crosses.png")
  Press 'File'; Press 'Save picture'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Save the map as a picture', (Join-Path (Resolve-Path $Out) 'decorated'))){ throw 'no dialog to save with' }
  Start-Sleep -Seconds 3
  "decorated.png exists: $(Test-Path (Join-Path $Out 'decorated.png'))"
  [Shot]::Save($h, "$Out\decorations-saved.png")
  Press '3D'; Start-Sleep 4; [Shot]::Save($h, "$Out\decorations-3d.png")
}
finally { Stop-It }
