# Opens two tables of points over the hills, through "Open" and the dialog "Points from a table": one without a header, whose
# columns are found by where the points fall, and one with a header and decimal commas, which is left. Captures each step. Run
# from the repository root, with the raster of make_sample.py as -File and the folder that make_points.py wrote into as -Tables.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File, [Parameter(Mandatory)][string]$Tables)
. (Join-Path $PSScriptRoot 'drive-window.ps1')
function Open-Table($name){
  Press 'File'; Press 'Open'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Open files', (Join-Path (Resolve-Path $Tables) $name))){ throw 'no dialog to open a file with' }
  Start-Sleep -Seconds 2
}
try {
  Start-Sleep -Seconds 2
  Open-Table 'points.txt'; [Shot]::Save($h,"$Out\table-found.png")
  "found on the map: $([bool](Find 'They lie where the layers of the map are.'))"
  Press 'Add as a layer'; Start-Sleep -Seconds 2; [Shot]::Save($h,"$Out\table-layer.png")
  Open-Table 'survey.csv'; [Shot]::Save($h,"$Out\table-named.png")
  Choose 'Separator' 'Commas'; Start-Sleep 1; [Shot]::Save($h,"$Out\table-commas.png")
  Choose 'Separator' 'Semicolons'; Choose 'Height' 'None'; Start-Sleep 1; [Shot]::Save($h,"$Out\table-flat.png")
  Press 'Cancel'; Start-Sleep 1; [Shot]::Save($h,"$Out\table-left.png")
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
