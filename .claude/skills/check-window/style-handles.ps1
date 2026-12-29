# Light from several sides, and a handle of the histogram in the panel "Style" dragged with the mouse. Captures each step. Run from the
# repository root, with -File the hills that make_sample.py writes (see SKILL.md).
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File)
. (Join-Path $PSScriptRoot 'drive-window.ps1')
try {
  Start-Sleep -Seconds 3
  Press 'Layer hills'; Press 'Style of hills'
  Choose 'Show as:' 'Relief (hillshade)'; Choose 'Light:' 'From several sides'; Start-Sleep 2
  [Shot]::Save($h,"$Out\several-sides.png")
  "direction hidden: $(-not $w.FindFirst($T::Descendants,(New-Object Windows.Automation.PropertyCondition($A::NameProperty,'Light from:'))))"
  Choose 'Show as:' 'One band'; Start-Sleep 2
  [Shot]::Save($h,"$Out\handles-before.png")
  $r = (Find 'Lower end of the range of band 1').Current.BoundingRectangle
  $from = [Shot]::Inside($h, [int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height - 4))
  # A posted drag of a handle is lost: with the real pointer elsewhere, Windows says between the moves that the mouse has
  # left the window, which ends the press. So the handle is clicked, which focuses it, and moved with the arrow keys.
  [Shot]::Click($h, $from.X, $from.Y); Start-Sleep -Milliseconds 500
  foreach ($i in 1..8) { [Shot]::Key($h, 0x27); Start-Sleep -Milliseconds 150 }
  Start-Sleep 2
  [Shot]::Save($h,"$Out\handles-moved.png")
  "moved"
  # Only the values between two limits, with their own pair of handles, the rest of the histogram shaded, and what lies between them.
  Press 'Show only values between two limits'; Start-Sleep 3
  [Shot]::Save($h,"$Out\only.png")
  "area shown: $([bool]$w.FindFirst($T::Descendants,(New-Object Windows.Automation.PropertyCondition($A::NameProperty,'Area shown:'))))"
  $r = (Find 'Lowest value seen of band 1').Current.BoundingRectangle
  $from = [Shot]::Inside($h, [int]($r.X + $r.Width / 2), [int]($r.Y + 4))
  [Shot]::Click($h, $from.X, $from.Y); Start-Sleep -Milliseconds 500
  foreach ($i in 1..8) { [Shot]::Key($h, 0x25); Start-Sleep -Milliseconds 150 }
  Start-Sleep 3
  [Shot]::Save($h,"$Out\only-moved.png")
  "limit moved"
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
