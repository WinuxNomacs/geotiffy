# Uses the shape tools of the panel "Analyse" that take a raster, on a project of the hills and the fields: "Statistics in polygons",
# which refuses the path and the well of the fields, then "Heights from a raster" along the edges, saved through the dialog as
# $Out\draped.gpkg, which becomes a layer, and the options of "Values at points". Captures each step. Run from the repository root,
# with a project that holds a file of make_sample.py and one of make_fields.py, in that order.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File)
. (Join-Path $PSScriptRoot 'drive-window.ps1')
function Make-File($name){ Remove-Item "$Out\$name.gpkg" -ErrorAction SilentlyContinue; Press 'Make a new file'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Save the new shapes', (Join-Path (Resolve-Path $Out) $name))){ throw 'no dialog to save the shapes with' }
  Start-Sleep -Seconds 3; "$name.gpkg exists: $(Test-Path "$Out\$name.gpkg")" }
try {
  Start-Sleep -Seconds 3
  Press 'Layer fields'; Press 'Analyse of fields'; Start-Sleep 1
  Choose 'Make:' 'Statistics in polygons'; Start-Sleep 1; [Shot]::Save($h,"$Out\raster-statistics.png")
  Make-File 'summed'; [Shot]::Save($h,"$Out\raster-refused.png")
  Choose 'Make:' 'Heights from a raster'; Press 'Along the edges, a pixel apart'; Start-Sleep 1; [Shot]::Save($h,"$Out\raster-heights.png")
  Make-File 'draped'; [Shot]::Save($h,"$Out\raster-draped.png")
  Choose 'Make:' 'Values at points'; Start-Sleep 1; [Shot]::Save($h,"$Out\raster-values.png")
  # The project has a new layer, so closing asks.
  $p.CloseMainWindow()|Out-Null; Start-Sleep 1; Press 'Close without saving'
} catch { "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally {
  if(-not $p.WaitForExit(6000)){ Stop-It } else { 'exit code 0x{0:X}' -f $p.ExitCode }
}
