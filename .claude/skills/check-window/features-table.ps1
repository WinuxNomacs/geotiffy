# Shows the features of the layer "fields" in the panel "Table": sorted by a column, a row selected, features picked on the map in a
# rectangle, selected by an expression, and the selected ones saved as $Out\woods.gpkg, which becomes a layer. Captures each step. Run
# from the repository root, with the file that make_fields.py writes.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File)
. (Join-Path $PSScriptRoot 'drive-window.ps1')
# Puts a text into a field, as a screen reader would.
function Enter-Text($field,$text){ $type=New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty,[Windows.Automation.ControlType]::Edit)
  $name=New-Object Windows.Automation.PropertyCondition($A::NameProperty,$field); $both=New-Object Windows.Automation.AndCondition($type,$name)
  $e=$w.FindFirst($T::Descendants,$both); if(-not $e){throw "no field: $field"}
  $e.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($text); Start-Sleep -Milliseconds 500; "entered $text" }
try {
  Start-Sleep -Seconds 2
  Press 'Layer fields'; Press 'Table of fields'; Start-Sleep 1; Press 'Zoom to all'; Start-Sleep 1; [Shot]::Save($h,"$Out\table.png")
  ClickOn (Find 'Sort by trees'); Start-Sleep 1; [Shot]::Save($h,"$Out\table-sorted.png")
  ClickOn (Find 'Feature 2'); Start-Sleep 1; [Shot]::Save($h,"$Out\table-row.png")
  Press 'Pick on the map: Rectangle'
  $r=$w.Current.BoundingRectangle
  $one=[Shot]::Inside($h,[int]($r.X+$r.Width*0.45),[int]($r.Y+$r.Height*0.25))
  $other=[Shot]::Inside($h,[int]($r.X+$r.Width*0.7),[int]($r.Y+$r.Height*0.45))
  Click $one.X $one.Y; Click $other.X $other.Y; Start-Sleep 1; [Shot]::Save($h,"$Out\table-rectangle.png")
  Press 'Pick on the map: Rectangle'
  Enter-Text 'Expression' "kind = 'wood'"; Press 'Select'; Start-Sleep 1; [Shot]::Save($h,"$Out\table-expression.png")
  Press 'Only the selected'; Start-Sleep 1; [Shot]::Save($h,"$Out\table-only.png")
  Remove-Item "$Out\woods.gpkg" -ErrorAction SilentlyContinue; Press 'Save them as'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Save features', (Join-Path (Resolve-Path $Out) 'woods'))){ throw 'no dialog to save features with' }
  Start-Sleep -Seconds 3; "woods.gpkg exists: $(Test-Path "$Out\woods.gpkg")"; [Shot]::Save($h,"$Out\table-saved.png")
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
