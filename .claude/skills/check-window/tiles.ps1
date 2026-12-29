# Makes map tiles in the real window, as one file and as a folder: $Out\hills.mbtiles and $Out\pieces.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File)
. (Join-Path $PSScriptRoot 'drive-window.ps1')
try {
  Start-Sleep -Seconds 3
  Remove-Item "$Out\hills.mbtiles" -ErrorAction SilentlyContinue
  Press 'File'; Press 'Save map tiles'; Start-Sleep 3; [Shot]::Save($h,"$Out\tiles.png")
  Press 'Save map tiles'; Start-Sleep 2
  if(-not [Shot]::SaveAs('Save the map tiles', "$(Resolve-Path $Out)\hills")){ throw 'no dialog to save with' }
  for($i = 0; $i -lt 30 -and -not (Test-Path "$Out\hills.mbtiles"); $i++){ Start-Sleep 1 }
  Start-Sleep 1; "hills.mbtiles exists: $(Test-Path "$Out\hills.mbtiles")"; [Shot]::Save($h,"$Out\tiles-saved.png")
  Choose 'Make:' 'A folder of pictures'; Choose 'Tiles:' 'WebP'; Press 'Sharp on phones'; Press 'Levels that suit the map'
  Start-Sleep 2; [Shot]::Save($h,"$Out\tiles-folder.png")
  if(Test-Path "$Out\pieces"){ throw "$Out\pieces is there already" }
  Press 'Save map tiles'; Start-Sleep 2
  if(-not [Shot]::SaveAs('Name a new folder for the map tiles', "$(Resolve-Path $Out)\pieces")){ throw 'no dialog to name a folder with' }
  for($i = 0; $i -lt 30 -and -not (Test-Path "$Out\pieces"); $i++){ Start-Sleep 1 }
  Start-Sleep 1; "tiles.json exists: $(Test-Path "$Out\pieces\tiles.json")"; [Shot]::Save($h,"$Out\tiles-folder-saved.png")
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
