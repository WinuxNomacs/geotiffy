# The page "Layouts" in the real window: opens the file, shows the page "Layouts", adds a layout (a map of view 1 on A4 across), adds a
# legend and a text by clicks on the page, moves the text with the arrow keys, undoes, exports the page as $Out\page.pdf, and
# goes back to the map. Captures each step. Run from the repository root.
# The points on the page are fractions of the paper (A4 across), which is fitted in the middle of "The page", 24 points clear all round
# (36 pixels at 150 %; the fractions are wide enough for other scales).
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File)
. (Join-Path $PSScriptRoot 'drive-window.ps1')
# A point in the window, as a fraction across the paper and down it.
function On-Page($across,$down){
  $room=(Find 'The page').Current.BoundingRectangle; $width=[Math]::Min($room.Width - 72, ($room.Height - 72) * 297 / 210)
  $height=$width * 210 / 297; $left=$room.X + ($room.Width - $width) / 2; $top=$room.Y + ($room.Height - $height) / 2
  [Shot]::Inside($h,[int]($left + $width * $across),[int]($top + $height * $down)) }
try {
  Start-Sleep -Seconds 3
  Press 'Layouts'; Start-Sleep 1; [Shot]::Save($h,"$Out\designer-empty.png")
  Press 'Add'; Start-Sleep -Seconds 3; [Shot]::Save($h,"$Out\designer-map.png")
  # A click, not a drag: the page follows a drag only where it is hovered, and posted movements leave the real mouse elsewhere, so
  # Windows says at once that the mouse has left. The window tests drag on the page.
  Press 'Legend'; $at=On-Page 0.7 0.55; Click $at.X $at.Y; Start-Sleep -Seconds 2
  [Shot]::Save($h,"$Out\designer-legend.png")
  Press 'Text'; $at=On-Page 0.2 0.25; Click $at.X $at.Y; Start-Sleep 1; [Shot]::Save($h,"$Out\designer-text.png")
  foreach($i in 1..5){ [Shot]::Key($h,0x27); Start-Sleep -Milliseconds 200 }; Start-Sleep 1; [Shot]::Save($h,"$Out\designer-moved.png")
  Press 'Undo'; Start-Sleep 1; [Shot]::Save($h,"$Out\designer-undone.png")
  Remove-Item "$Out\page.pdf" -ErrorAction SilentlyContinue
  Press 'Export'; Start-Sleep 1; [Shot]::Save($h,"$Out\designer-export.png"); Press "Export$([char]0x2026)"; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Export the layout', (Join-Path (Resolve-Path $Out) 'page'))){ throw 'no dialog to export with' }
  Start-Sleep -Seconds 5; "page.pdf exists: $(Test-Path "$Out\page.pdf")"; [Shot]::Save($h,"$Out\designer-exported.png")
  Press 'Back to the map'; Start-Sleep 1; [Shot]::Save($h,"$Out\designer-back.png")
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
