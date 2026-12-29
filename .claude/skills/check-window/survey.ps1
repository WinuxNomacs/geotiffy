# The tool "Check against points" in the real window: opens the survey of make_survey.py through "Open" and the dialog "Points from a
# table", checks the hills of make_sample.py against it in the panel "Analyse", goes to a point from the table, and looks at the points
# in 3D. Captures each step. Run from the repository root, with the raster as -File and the folder of survey.csv as -Tables.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File, [Parameter(Mandatory)][string]$Tables)
. (Join-Path $PSScriptRoot 'drive-window.ps1')
try {
  Start-Sleep -Seconds 2
  Press 'File'; Press 'Open'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Open files', (Join-Path (Resolve-Path $Tables) 'survey.csv'))){ throw 'no dialog to open a file with' }
  Start-Sleep -Seconds 2; Press 'Add as a layer'; Start-Sleep -Seconds 2
  Press 'Layer hills'; Press 'Analyse of hills'; Start-Sleep 1
  Choose 'Tool:' 'Check against points'; Start-Sleep -Seconds 2; [Shot]::Save($h,"$Out\survey.png")
  "largest said: $([bool](Find '-4 at S7'))"
  ClickOn (Find 'S13'); Start-Sleep -Seconds 2; [Shot]::Save($h,"$Out\survey-point.png")
  Press '3D'; Start-Sleep -Seconds 4; [Shot]::Save($h,"$Out\survey-3d.png")
  Press '3D'; Start-Sleep 1
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
