# The page "Layouts" while a layer has edits that are not saved: it names the layer, and shows the new pixels once they are saved. Works on
# a copy of the file in $Out. Captures each step. Run from the repository root.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File)
$copy=Join-Path (Resolve-Path $Out) 'edited.tif'; Copy-Item $File $copy -Force; $File=$copy
. (Join-Path $PSScriptRoot 'drive-window.ps1')
try {
  Start-Sleep -Seconds 2
  Press 'Layouts'; Start-Sleep 1; Press 'Add'; Start-Sleep -Seconds 3; Press 'Back to the map'; Start-Sleep 1
  Press 'Layer edited'; Press 'Edit of edited'; Start-Sleep 1
  Choose 'Change:' 'A drawn rectangle'; Click 700 450; Click 1100 750; Choose 'They are:' 'Set to no data'
  Press 'Change the pixels'; Start-Sleep 1; [Shot]::Save($h,"$Out\layout-edits-map.png")
  Press 'Layouts'; Start-Sleep -Seconds 3; [Shot]::Save($h,"$Out\layout-edits-lacking.png")
  Press 'Export'; Start-Sleep 1; [Shot]::Save($h,"$Out\layout-edits-export.png"); Press 'Cancel'
  Press 'Back to the map'; Start-Sleep 1; Press 'Save'; Start-Sleep -Seconds 3
  Press 'Layouts'; Start-Sleep -Seconds 3; [Shot]::Save($h,"$Out\layout-edits-saved.png")
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
