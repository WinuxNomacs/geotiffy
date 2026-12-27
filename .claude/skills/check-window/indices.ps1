# Indices in the real window: NDVI of the drone file that make_spectral.py writes, as a live layer, then EVI, which asks for the factor
# of reflectance of whole numbers. Captures each step. Run from the repository root.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File)
. (Join-Path $PSScriptRoot 'drive-window.ps1')
$has={ param($name) [bool]$w.FindFirst($T::Descendants,(New-Object Windows.Automation.PropertyCondition($A::NameProperty,$name))) }
$name=[IO.Path]::GetFileNameWithoutExtension($File)
try {
  Start-Sleep -Seconds 2
  Press "Layer $name"; Press "Analyse of $name"; Choose 'Tool:' 'Calculate'; Choose 'Index:' 'NDVI'; Start-Sleep 1
  [Shot]::Save($h,"$Out\index-ndvi.png")
  Choose 'Result:' 'A layer on the map'; Press 'Add to the map'; Start-Sleep 4; [Shot]::Save($h,"$Out\index-live.png")
  "live layer: $(& $has 'More for NDVI')"
  Press "Layer $name"; Press "Analyse of $name"; Start-Sleep 1; Choose 'Index:' 'EVI'; Start-Sleep 1; [Shot]::Save($h,"$Out\index-evi.png")
  Enter-Number 'Reflectance is the value times:' '0.0001'; Start-Sleep 1; [Shot]::Save($h,"$Out\index-factor.png")
} catch { "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally {
  if($p.HasExited){ 'exit code 0x{0:X}' -f $p.ExitCode } else { Stop-It }
}
