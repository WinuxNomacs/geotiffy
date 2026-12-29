# Uses the shape tools of the panel "Analyse" on the layer "fields": a buffer of 100 m around its features, saved through the dialog as
# $Out\around.gpkg, which becomes a layer, then the hulls of the same kind, and the check of the shapes. Then the fields clipped with
# the buffer, the options of a join by location, and the fields selected by location in the panel "Table". Captures each step. Run from
# the repository root, with a file that make_fields.py writes.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File)
. (Join-Path $PSScriptRoot 'drive-window.ps1')
# Puts a text into a field, as a screen reader would.
function Enter-Text($field,$text){ $type=New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty,[Windows.Automation.ControlType]::Edit)
  $name=New-Object Windows.Automation.PropertyCondition($A::NameProperty,$field); $both=New-Object Windows.Automation.AndCondition($type,$name)
  $e=$null; for($i=0;$i -lt 40 -and -not $e;$i++){ $e=$w.FindFirst($T::Descendants,$both); if(-not $e){Start-Sleep -Milliseconds 100} }
  if(-not $e){throw "no field: $field"}
  $e.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($text); Start-Sleep -Milliseconds 500; "entered $text" }
# Makes the new file through the dialog.
function Make-File($name){ Remove-Item "$Out\$name.gpkg" -ErrorAction SilentlyContinue; Press 'Make a new file'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Save the new shapes', (Join-Path (Resolve-Path $Out) $name))){ throw 'no dialog to save the shapes with' }
  Start-Sleep -Seconds 3; "$name.gpkg exists: $(Test-Path "$Out\$name.gpkg")" }
try {
  Start-Sleep -Seconds 2
  Press 'Layer fields'; Press 'Analyse of fields'; Start-Sleep 1; [Shot]::Save($h,"$Out\shapes-panel.png")
  Enter-Text 'Distance:' '100'; Start-Sleep 1; [Shot]::Save($h,"$Out\shapes-buffer.png")
  Make-File 'around'; [Shot]::Save($h,"$Out\shapes-around.png")
  Choose 'Make:' 'Hull'; Press 'kind'; Start-Sleep 1; [Shot]::Save($h,"$Out\shapes-hull.png")
  Make-File 'hulls'; [Shot]::Save($h,"$Out\shapes-hulls.png")
  Choose 'Make:' 'Check shapes'; Press 'Check'; Start-Sleep 2; [Shot]::Save($h,"$Out\shapes-checked.png")
  Choose 'Make:' 'Clip'; Start-Sleep 1; [Shot]::Save($h,"$Out\shapes-clip.png")
  Make-File 'clipped'; [Shot]::Save($h,"$Out\shapes-clipped.png")
  Choose 'Make:' 'Join by location'; Start-Sleep 1; [Shot]::Save($h,"$Out\shapes-join.png")
  Press 'Layer fields'; Press 'Table of fields'; Start-Sleep 1; Press 'Select by location'; Start-Sleep 2; [Shot]::Save($h,"$Out\shapes-located.png")
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
