# Bookmarks and the whole map in the real window: opens the file, keeps the view as a bookmark, zooms to the actual size, goes back
# to the bookmark, opens the whole map, clicks on it near its top left corner, and puts the view in 3D. Captures each step. Run from
# the repository root. With -Warp it draws with WARP, the software renderer of Windows.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File, [switch]$Warp)
if ($Warp) { $env:WGPU_ADAPTER_NAME = 'Microsoft Basic Render Driver' }
. (Join-Path $PSScriptRoot 'drive-window.ps1')
try {
  Start-Sleep -Seconds 3
  Press 'View'; Press 'Bookmarks'; Press 'Add a bookmark'; Start-Sleep -Milliseconds 300; [Shot]::Key($h, 0x0D); Start-Sleep 1
  [Shot]::Save($h, "$Out\bookmarks-added.png")
  Press 'View'; Press 'Actual size'; Start-Sleep 2; [Shot]::Save($h, "$Out\bookmarks-actual.png")
  Press 'Bookmark Bookmark 1'; Start-Sleep 2; [Shot]::Save($h, "$Out\bookmarks-back.png")
  Press 'View'; Press 'Actual size'; Start-Sleep 1
  Press 'View'; Press 'Whole map'; Start-Sleep 3; [Shot]::Save($h, "$Out\whole-map.png")
  $r = (Find 'The whole map').Current.BoundingRectangle
  "whole map: $([int]$r.Width) x $([int]$r.Height)"
  $at = [Shot]::Inside($h, [int]($r.X + $r.Width * 0.2), [int]($r.Y + $r.Height * 0.2)); Click $at.X $at.Y; Start-Sleep 2
  [Shot]::Save($h, "$Out\whole-map-clicked.png")
  Press '3D'; Start-Sleep 4; [Shot]::Save($h, "$Out\whole-map-3d.png")
}
finally { Stop-It }
