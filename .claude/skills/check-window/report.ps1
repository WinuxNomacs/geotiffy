# The report of the piles in "Volume": the polygons of a layer named by "name", a density, the tonnes under "Results", and "Save report"
# through the dialog. Captures each step. Run from the repository root, with -File the project that make_piles.py writes.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File)
Remove-Item "$Out\piles.html" -ErrorAction SilentlyContinue
. (Join-Path $PSScriptRoot 'drive-window.ps1')
try {
  Start-Sleep -Seconds 3
  Press 'Layer site'; Press 'Analyse of site'; Choose 'Tool:' 'Volume'
  Choose 'Within:' 'The polygons of a layer'; Start-Sleep 2; Choose 'Names:' 'name'
  Enter-Number 'Density:' '1.6'; [Shot]::Key($h,0x0D)
  Press 'Measure'; Start-Sleep 3; [Shot]::Save($h,"$Out\volume-tonnes.png")
  "tonnes said: $([bool](Find 'Above, t'))"
  Press 'Save report'; Start-Sleep 2
  if(-not [Shot]::SaveAs('Save report', "$(Resolve-Path $Out)\piles")){ throw 'no dialog to save with' }
  Start-Sleep -Seconds 4; [Shot]::Save($h,"$Out\report-saved.png")
  "piles.html exists: $(Test-Path "$Out\piles.html")"
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
