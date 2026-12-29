# Opens a GeoPackage with rasters and a layer of points: the dialog "Layers of a GeoPackage", all of them on the map, and the
# panel "Edit", which says that such a raster is only read. Captures each step. Run from the repository root, with the file of
# make_geopackage.py as -File.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File)
. (Join-Path $PSScriptRoot 'drive-window.ps1')
try {
  Start-Sleep -Seconds 2
  "dialog: $([bool](Find 'Layers of a GeoPackage'))"; [Shot]::Save($h,"$Out\gpkg-dialog.png")
  Press 'Add 3 layers'; Start-Sleep -Seconds 3; [Shot]::Save($h,"$Out\gpkg-layers.png")
  Press 'More for shade'; Press 'Remove from the map'; Start-Sleep -Seconds 2; [Shot]::Save($h,"$Out\gpkg-ground.png")
  Press 'Layer ground'; Press 'Edit of ground'; Start-Sleep -Seconds 2; [Shot]::Save($h,"$Out\gpkg-edit.png")
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
