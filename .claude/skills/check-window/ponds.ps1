# Does the job "Find standing water" on the site of make_ponds.py: finds the ponds, lets less rain fall, shows a pond, sets a drain in the
# hollow in the middle of the map, shows what was taken for a building, looks at the water in 3D, says what was seen on site at a pond,
# saves the ponds as a layer and writes the report.
# Captures each step. Run from the repository root.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File, [int]$Wait=60)
. (Join-Path $PSScriptRoot 'drive-window.ps1')
function Is-Shown($n){ $shown=New-Object Windows.Automation.PropertyCondition($A::NameProperty,$n); $null -ne $w.FindFirst($T::Descendants,$shown) }
function Wait-For($n){ $since=Get-Date
  while(-not (Is-Shown $n)){ if(((Get-Date)-$since).TotalSeconds -gt $Wait){ throw "no $n" }; Start-Sleep -Milliseconds 100 }
  "$n after {0:n1} s" -f ((Get-Date)-$since).TotalSeconds }
# A place on the map, as fractions of the part of the window between the panels.
function At($across,$down){ $r=(Find 'Map').Current.BoundingRectangle; [Shot]::Inside($h,[int]($r.X+$r.Width*$across),[int]($r.Y+$r.Height*$down)) }
try {
  Start-Sleep -Seconds 3
  Press 'Jobs'; Press 'Find standing water'; Start-Sleep 1; [Shot]::Save($h,"$Out\ponds-asked.png")
  Press 'Find the ponds'; Wait-For 'Every low spot full'; Start-Sleep 2; [Shot]::Save($h,"$Out\ponds-full.png")
  "groups: ground $(Is-Shown 'On the ground (2)'), roof $(Is-Shown 'On a roof (1)')"
  # The slider is set as a screen reader sets it, since a posted drag of it is lost. Its tenth stop is an amount of rain, which has a field.
  $slider=New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty,[Windows.Automation.ControlType]::Slider)
  $rain=New-Object Windows.Automation.AndCondition($slider,(New-Object Windows.Automation.PropertyCondition($A::NameProperty,'Rain:')))
  $e=$w.FindFirst($T::Descendants,$rain); if(-not $e){ throw 'no slider of rain' }
  $range=$e.GetCurrentPattern([Windows.Automation.RangeValuePattern]::Pattern); "slider from $($range.Current.Minimum) to $($range.Current.Maximum), at $($range.Current.Value)"
  $range.SetValue(10); Wait-For 'Amount:'; Start-Sleep 2; [Shot]::Save($h,"$Out\ponds-rain.png")
  Press 'Fill every low spot'; Wait-For 'Every low spot full'
  Press 'Pond 1'; Wait-For 'The dark dot on the map is where it runs over.'; Start-Sleep 1; [Shot]::Save($h,"$Out\ponds-one.png"); Press 'Back'; Start-Sleep 1
  Press 'Water can leave here'; $to=At 0.5 0.5; Click $to.X $to.Y; Wait-For 'Water leaves at 1 place.'; Start-Sleep 3; [Shot]::Save($h,"$Out\ponds-drain.png")
  Press 'Take all away'; Start-Sleep 3; "drain taken away: $(-not (Is-Shown 'Water leaves at 1 place.'))"
  Press 'Correct trees and buildings'; Wait-For 'Paint Building'; Start-Sleep 2; [Shot]::Save($h,"$Out\ponds-kinds.png")
  Press 'Correct trees and buildings'; Start-Sleep 2
  Press '3D'; Start-Sleep -Seconds 5; [Shot]::Save($h,"$Out\ponds-3d.png"); Press '3D'; Start-Sleep 1
  # What was seen on site: the first pond on the ground is there and on a path, the next is not there and fades.
  Press 'Pond 2'; Start-Sleep 1; ClickOn (Find 'Confirmed'); Start-Sleep 1; Press 'On a path'; Start-Sleep 1
  Press 'Next'; Start-Sleep 1; ClickOn (Find 'Not there'); Start-Sleep 3; [Shot]::Save($h,"$Out\ponds-seen.png")
  "seen: confirmed $(Is-Shown 'On the ground (2, 1 confirmed)')"
  Remove-Item "$Out\ponds.gpkg" -ErrorAction SilentlyContinue; Press 'Save the ponds as a layer'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Save the ponds', (Join-Path (Resolve-Path $Out) 'ponds'))){ throw 'no dialog to save the ponds with' }
  Start-Sleep -Seconds 3; "ponds.gpkg exists: $(Test-Path "$Out\ponds.gpkg")"; [Shot]::Save($h,"$Out\ponds-saved.png")
  Press 'Go on to the report'; Wait-For 'Save the report'; Start-Sleep 1; [Shot]::Save($h,"$Out\ponds-report.png")
  Remove-Item "$Out\ponds-report.html" -ErrorAction SilentlyContinue; Press 'Save the report'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Save report', (Join-Path (Resolve-Path $Out) 'ponds-report'))){ throw 'no dialog to save the report with' }
  Start-Sleep -Seconds 4; "report exists: $(Test-Path "$Out\ponds-report.html")"
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
