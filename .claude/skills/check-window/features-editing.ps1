# Edits the features of the layer "fields" in the panel "Table": adds a column, calculates another, takes the calculation back and makes
# it again, changes a cell by a double-click, and saves into the file. Captures each step. Run from the repository root, with a file that
# make_fields.py writes: it is changed.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File)
. (Join-Path $PSScriptRoot 'drive-window.ps1')
# Puts a text into a field, as a screen reader would.
function Enter-Text($field,$text){ $type=New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty,[Windows.Automation.ControlType]::Edit)
  $name=New-Object Windows.Automation.PropertyCondition($A::NameProperty,$field); $both=New-Object Windows.Automation.AndCondition($type,$name)
  $e=$null; for($i=0;$i -lt 40 -and -not $e;$i++){ $e=$w.FindFirst($T::Descendants,$both); if(-not $e){Start-Sleep -Milliseconds 100} }
  if(-not $e){throw "no field: $field"}
  $e.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($text); Start-Sleep -Milliseconds 500; "entered $text" }
try {
  Start-Sleep -Seconds 2
  Press 'Layer fields'; Press 'Edit of fields'; Start-Sleep 1; Press 'Zoom to all'; Start-Sleep 1; [Shot]::Save($h,"$Out\edit-start.png")
  Enter-Text 'Name of the new column' 'note'; Press 'Add column'; Start-Sleep 2; [Shot]::Save($h,"$Out\edit-added.png")
  Enter-Text 'Column to calculate' 'half'; Enter-Text 'Expression to calculate' 'trees / 2'; Press 'Calculate'; Start-Sleep 2
  [Shot]::Save($h,"$Out\edit-calculated.png")
  Press 'Undo'; Start-Sleep 2; [Shot]::Save($h,"$Out\edit-undone.png")
  Press 'Redo'; Start-Sleep 2; [Shot]::Save($h,"$Out\edit-redone.png")
  # The number of the row comes first, then its kind.
  $r=(Find 'Feature 1').Current.BoundingRectangle; $at=[Shot]::Inside($h,[int]($r.X+115),[int]($r.Y+$r.Height/2))
  [Shot]::DoubleClick($h,$at.X,$at.Y); Start-Sleep 1
  [Shot]::Save($h,"$Out\edit-cell.png")
  Enter-Text 'Value of the cell' 'meadow'; [Shot]::Key($h,0x0D); Start-Sleep 2; [Shot]::Save($h,"$Out\edit-typed.png")
  Press 'Save'; Start-Sleep 3; [Shot]::Save($h,"$Out\edit-saved.png")
  $saved=Get-Content $File -Raw
  "saved half: $($saved -match '"half"')"; "saved meadow: $($saved -match '"meadow"')"
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
