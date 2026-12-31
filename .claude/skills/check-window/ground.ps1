# Opens a project of a photo over its surface model, shows it in 3D with the surface hidden, tells the values at a place there, and
# fills a hollow with water from the photo. $X, $Y is a place in the window that is over the photo. Run from the repository root.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File, [Parameter(Mandatory)][string]$Photo, [Parameter(Mandatory)][string]$Surface, [int]$X=900, [int]$Y=600)
. (Join-Path $PSScriptRoot 'drive-window.ps1')
function Is-Shown($n){ $shown=New-Object Windows.Automation.PropertyCondition($A::NameProperty,$n); $null -ne $w.FindFirst($T::Descendants,$shown) }
try {
  Start-Sleep -Seconds 4; [Shot]::Save($h,"$Out\ground-flat.png")
  Press '3D'; Start-Sleep -Seconds 6; [Shot]::Save($h,"$Out\ground-3d.png")
  Press "Show $Surface"; Start-Sleep -Seconds 3; Click $X $Y; Start-Sleep -Seconds 2; [Shot]::Save($h,"$Out\ground-hidden.png")
  "hidden ground told: $(Is-Shown 'The ground of the map, which is hidden')"
  Press '3D'; Start-Sleep -Seconds 2
  Press "Layer $Photo"; Press "Analyse of $Photo"; Choose 'Tool:' 'Fill with water'; Start-Sleep 1
  Click $X $Y; Start-Sleep -Seconds 4; [Shot]::Save($h,"$Out\ground-water.png")
  "water found: $(Is-Shown 'Spills over at')"
  # As it was, so that closing asks nothing.
  Press "Show $Surface"
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
