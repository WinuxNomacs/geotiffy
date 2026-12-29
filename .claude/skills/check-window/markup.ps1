# Opens a KML or GPX file with several layers: the dialog "Layers of a KML file" (or GPX), then all of them on the map. Captures
# each step. Run from the repository root, with a file of make_markup.py as -File, its kind as -Kind and its number of layers as -Count.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File, [Parameter(Mandatory)][string]$Kind,
      [Parameter(Mandatory)][int]$Count)
. (Join-Path $PSScriptRoot 'drive-window.ps1')
try {
  Start-Sleep -Seconds 2
  "dialog: $([bool](Find "Layers of a $Kind file"))"; [Shot]::Save($h,"$Out\$Kind-dialog.png")
  Press "Add $Count layers"; Start-Sleep -Seconds 3; [Shot]::Save($h,"$Out\$Kind-layers.png")
  Start-Sleep -Seconds 8; [Shot]::Save($h,"$Out\$Kind-later.png")
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
