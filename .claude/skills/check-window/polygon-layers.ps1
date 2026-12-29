# The polygons of a layer of the map in "Zones", "Volume", "Export" and "Edit". Captures each step. Run from the repository root, with
# -File a project of the files that make_fields.py and make_sample.py write, fields on top (see SKILL.md).
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File)
. (Join-Path $PSScriptRoot 'drive-window.ps1')
try {
  Start-Sleep -Seconds 3
  Press 'Layer hills'; Press 'Analyse of hills'; Choose 'Tool:' 'Zones'
  Choose 'Zones:' 'The polygons of a layer'; Start-Sleep 2; [Shot]::Save($h,"$Out\zones-layer.png")
  "left out said: $([bool](Find '2 features without polygons are left out.'))"
  Choose 'Names:' 'kind'; Press 'Sum up'; Start-Sleep 3; [Shot]::Save($h,"$Out\zones-summed.png")
  Choose 'Tool:' 'Volume'; Choose 'Within:' 'The polygons of a layer'; Start-Sleep 1
  Press 'Measure'; Start-Sleep 3; [Shot]::Save($h,"$Out\volume-layer.png")
  Press 'Layer hills'; Press 'Export of hills'; Choose 'Keep:' 'The polygons of a layer'; Start-Sleep 2
  [Shot]::Save($h,"$Out\export-layer.png")
  # Below two other panels, "Edit" has no room to show "Change:".
  Press 'Close the panel Analyse'; Press 'Close the panel Export'
  Press 'Layer hills'; Press 'Edit of hills'; Choose 'Change:' 'The polygons of a layer'; Start-Sleep 2
  [Shot]::Save($h,"$Out\edit-layer.png")
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
