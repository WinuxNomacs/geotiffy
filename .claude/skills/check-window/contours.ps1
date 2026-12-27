# Contour lines in the real window: the hills that make_sample.py writes get "Contour lines" in the panel "Style", then lines alone,
# then a closer look with the key +, so that the difference follows the zoom and the labels are drawn anew. Captures each step. Run
# from the repository root.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File)
. (Join-Path $PSScriptRoot 'drive-window.ps1')
$has={ param($name) [bool]$w.FindFirst($T::Descendants,(New-Object Windows.Automation.PropertyCondition($A::NameProperty,$name))) }
try {
  Start-Sleep -Seconds 3
  [Shot]::Save($h,"$Out\contours-plain.png")
  Press 'Layer hills'; Press 'Style of hills'; Start-Sleep 2
  Press 'Contour lines'; Start-Sleep 4; [Shot]::Save($h,"$Out\contours-on.png")
  "every shown: $(& $has 'Every:')"
  Press 'Lines alone'; Start-Sleep 3; [Shot]::Save($h,"$Out\contours-alone.png")
  Press 'Lines alone'; Start-Sleep 2
  # A click on the map takes the keys from the panel. Then closer, three steps.
  $r=$w.Current.BoundingRectangle; $at=[Shot]::Inside($h,[int]($r.X+$r.Width*0.8),[int]($r.Y+$r.Height*0.5)); Click $at.X $at.Y
  foreach($i in 1..3){ [Shot]::Key($h,0xBB); Start-Sleep -Milliseconds 400 }
  Start-Sleep 4; [Shot]::Save($h,"$Out\contours-closer.png")
  $p.CloseMainWindow()|Out-Null; Start-Sleep 1
  if(& $has 'Close without saving'){ Press 'Close without saving' }
} catch { "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally {
  if(-not $p.WaitForExit(6000)){ Stop-It } else { 'exit code 0x{0:X}' -f $p.ExitCode }
}
