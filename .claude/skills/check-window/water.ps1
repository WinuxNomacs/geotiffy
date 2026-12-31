# Fills a hollow of a layer with water, raises it, looks at it in 3D, and asks where water flows, with the ring while the flow is
# worked out. Captures each step. The place clicked is $X, $Y, in pixels of the window. Run from the repository root.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File, [int]$X=900, [int]$Y=600, [string]$Least='', [int]$Wait=30)
. (Join-Path $PSScriptRoot 'drive-window.ps1')
$layer=[IO.Path]::GetFileNameWithoutExtension($File)
# Waits until the text is in the window.
function Wait-For($n){ $shown=New-Object Windows.Automation.PropertyCondition($A::NameProperty,$n); $since=Get-Date
  while(-not $w.FindFirst($T::Descendants,$shown)){ if(((Get-Date)-$since).TotalSeconds -gt $Wait){ throw "no $n" }; Start-Sleep -Milliseconds 100 }
  "$n after {0:n1} s" -f ((Get-Date)-$since).TotalSeconds }
try {
  Start-Sleep -Seconds 3
  Press "Layer $layer"; Press "Analyse of $layer"; Choose 'Tool:' 'Fill with water'
  if($Least){ Enter-Number 'Pass over hollows less deep than:' $Least }
  Click $X $Y; Wait-For 'Spills over at'; Start-Sleep 1; [Shot]::Save($h,"$Out\water.png")
  Press 'Zoom to the water'; Start-Sleep 2; [Shot]::Save($h,"$Out\water-near.png"); Press 'Back'; Start-Sleep 2
  Press '3D'; Start-Sleep -Seconds 5; [Shot]::Save($h,"$Out\water-3d.png"); Press '3D'; Start-Sleep 1
  Choose 'Tool:' 'Water flow'; Click ($X+1) $Y; Start-Sleep -Milliseconds 1500; [Shot]::Save($h,"$Out\flow-ring.png")
  Click $X $Y; Wait-For 'Water runs'; Start-Sleep 1; [Shot]::Save($h,"$Out\flow.png")
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
