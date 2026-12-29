# Sections across a line between the layers "old" and "new" of a project: draws a line across the heap, shows a section in the chart, compares
# the other way round and saves the drawing. Captures each step. Run from the repository root.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File)
Remove-Item "$Out\sections.dxf" -ErrorAction SilentlyContinue
. (Join-Path $PSScriptRoot 'drive-window.ps1')
# Ticks a box that is not ticked yet.
function Tick($n){ $e=Find $n; $toggle=$e.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern)
  if($toggle.Current.ToggleState -ne 'On'){ $toggle.Toggle(); Start-Sleep -Milliseconds 700 }; "ticked $n" }
try {
  Start-Sleep -Seconds 2
  Press 'Layer new'; Press 'Analyse of new'; Choose 'Tool:' 'Sections across a line'
  Tick 'Sections of new'; Tick 'Sections of old'
  # The heap lies in the middle of the layers, left of the panel "Analyse".
  Click 760 430; Click 1260 430; [Shot]::Key($h,0x0D); Start-Sleep -Seconds 4; [Shot]::Save($h,"$Out\sections.png")
  "compared said: $([bool]$w.FindFirst($T::Descendants,(New-Object Windows.Automation.PropertyCondition($A::NameProperty,'From every pixel'))))"
  Press 'Next'; Press 'Next'; Press 'Next'; Press 'Next'
  # A button pressed through the accessibility interface keeps the input: a click on the title of the chart gives it back.
  ClickOn (Find 'Chart')
  $chart=(Find 'Section 5 of new, old').Current.BoundingRectangle; $at=[Shot]::Inside($h,[int]($chart.X+$chart.Width*0.4),[int]($chart.Y+$chart.Height/2))
  foreach($dx in 0,4){ [Shot]::Move($h,$at.X+$dx,$at.Y); Start-Sleep -Milliseconds 400 }; [Shot]::Save($h,"$Out\sections-chart.png")
  # The layer "new" has its name in the panels "Layers" and "Chart" too: the entry of the list is a button.
  $type=New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty,[Windows.Automation.ControlType]::ComboBox)
  $name=New-Object Windows.Automation.PropertyCondition($A::NameProperty,'Earlier:'); ClickOn $w.FindFirst($T::Descendants,(New-Object Windows.Automation.AndCondition($type,$name)))
  $button=New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty,[Windows.Automation.ControlType]::Button); $new=New-Object Windows.Automation.PropertyCondition($A::NameProperty,'new'); ClickOn $w.FindFirst($T::Descendants,(New-Object Windows.Automation.AndCondition($button,$new)))
  Start-Sleep -Seconds 3; [Shot]::Save($h,"$Out\sections-swapped.png")
  Press '3D'; Start-Sleep -Seconds 6; [Shot]::Save($h,"$Out\sections-3d.png"); Press '3D'
  Press 'Save as DXF'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Save as DXF', "$(Resolve-Path $Out)\sections")){ throw 'no dialog to save with' }
  Start-Sleep -Seconds 3; "sections.dxf exists: $(Test-Path "$Out\sections.dxf")"
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
