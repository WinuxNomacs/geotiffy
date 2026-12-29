# An atlas on the page "Layouts" in the real window: opens the file of make_fields.py, adds a layout, gives it an atlas of the
# features in the settings of the page, makes its map follow the feature of each page, turns to the next page, adds a text with
# the field {feature.kind}, and exports a PDF of each page, named by its fields, into $Out. Captures each step. Run from the
# repository root.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File)
. (Join-Path $PSScriptRoot 'drive-window.ps1')
# A point in the window, as a fraction across the paper (A4 across) and down it, as in designer.ps1.
function On-Page($across,$down){
  $room=(Find 'The page').Current.BoundingRectangle; $width=[Math]::Min($room.Width - 72, ($room.Height - 72) * 297 / 210)
  $height=$width * 210 / 297; $left=$room.X + ($room.Width - $width) / 2; $top=$room.Y + ($room.Height - $height) / 2
  [Shot]::Inside($h,[int]($left + $width * $across),[int]($top + $height * $down)) }
try {
  Start-Sleep -Seconds 3
  Press 'Layouts'; Press 'Add'; Start-Sleep -Seconds 3
  Press 'One page for each feature of:'; Start-Sleep -Seconds 3
  Choose 'Order of the pages' 'trees'; Start-Sleep -Seconds 2; [Shot]::Save($h,"$Out\atlas-on.png")
  Press 'Map 1'; Start-Sleep 1
  Press 'Follows the feature'; Start-Sleep -Seconds 3; [Shot]::Save($h,"$Out\atlas-follows.png")
  Press 'Next'; Start-Sleep -Seconds 3; [Shot]::Save($h,"$Out\atlas-next.png")
  Press 'Text'; $at=On-Page 0.2 0.92; Click $at.X $at.Y; Start-Sleep 1
  Press '{feature.kind}'; Start-Sleep -Seconds 3; [Shot]::Save($h,"$Out\atlas-text.png")
  Get-ChildItem $Out -Filter '* ?.pdf' | Remove-Item
  Press 'Export'; ClickOn (Find 'Each in a file of its own'); Start-Sleep 1; [Shot]::Save($h,"$Out\atlas-export.png")
  Press "Export$([char]0x2026)"; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Export the layout', (Join-Path (Resolve-Path $Out) '{feature.kind} {page}.pdf'))){ throw 'no dialog to export with' }
  Start-Sleep -Milliseconds 300; [Shot]::Save($h,"$Out\atlas-exporting.png")
  Start-Sleep -Seconds 8; [Shot]::Save($h,"$Out\atlas-exported.png")
  "files: $((Get-ChildItem $Out -Filter '* ?.pdf' | Sort-Object Name | ForEach-Object Name) -join ', ')"
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
