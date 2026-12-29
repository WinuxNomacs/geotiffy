# Styles the vector layer "fields" in the panel "Style": colours by a column as a ramp, as classes and one by one, points as
# diamonds, the legend under the layer, labels by a column, a click on a field, and the style saved beside the file. Captures each step. Run from
# the repository root, with the file that make_fields.py writes.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File)
Remove-Item "$File.style.json" -ErrorAction SilentlyContinue
. (Join-Path $PSScriptRoot 'drive-window.ps1')
try {
  Start-Sleep -Seconds 2
  [Shot]::Save($h,"$Out\vector.png")
  Press 'Layer fields'; Press 'Style of fields'; [Shot]::Save($h,"$Out\vector-style.png")
  Choose 'Colour by:' 'trees'; Start-Sleep 1; [Shot]::Save($h,"$Out\vector-ramp.png")
  Choose 'Show as:' 'Classes'; Start-Sleep 1; [Shot]::Save($h,"$Out\vector-classes.png")
  Choose 'Colour by:' 'kind'; Choose 'Points as:' 'Diamonds'
  Start-Sleep 1; [Shot]::Save($h,"$Out\vector-values.png")
  Choose 'Label by:' 'kind'; Start-Sleep 2; [Shot]::Save($h,"$Out\vector-labels.png")
  Press 'Save'; Start-Sleep -Seconds 2; [Shot]::Save($h,"$Out\vector-kept.png")
  "style file exists: $(Test-Path "$File.style.json")"
  # The middle of the map, where the field in the middle lies.
  $r=$w.Current.BoundingRectangle; $at=[Shot]::Inside($h,[int]($r.X+$r.Width*0.62),[int]($r.Y+$r.Height/2))
  Click $at.X $at.Y; Start-Sleep 1; [Shot]::Save($h,"$Out\vector-clicked.png")
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
