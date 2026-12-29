# Converts heights in the real window: a surface that does not name its heights to heights above the sea, and back, and then what "Cut and fill" says
# of the two. Shows what is said before a country's model is downloaded, and downloads nothing. Run from the repository root with -File may.tif of make_jobs.py.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File)
$Out=(Resolve-Path $Out).Path; $File=(Resolve-Path $File).Path
Remove-Item "$Out\sea.tif","$Out\back.tif" -ErrorAction SilentlyContinue
. (Join-Path $PSScriptRoot 'drive-window.ps1')
$sea='EGM2008 height (EGM2008): World'; $ellipsoid='Above the ellipsoid'
function Write-It($name){ Press 'Write to a file'; Start-Sleep -Seconds 2; if(-not [Shot]::SaveAs('Write to a file',"$Out\$name")){ throw 'no dialog to write with' }; Start-Sleep -Seconds 5; "$name.tif exists: $(Test-Path "$Out\$name.tif")" }
# The first entry of a list that holds a text.
function Choose-Like($list,$text){ $all=$w.FindAll($T::Descendants,(New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty,[Windows.Automation.ControlType]::ComboBox)))
  foreach($e in $all){ if($e.Current.Name -eq $list){ ClickOn $e; break } }; Start-Sleep 1; [Shot]::Save($h,"$Out\models.png")
  foreach($e in $w.FindAll($T::Descendants,[Windows.Automation.Condition]::TrueCondition)){ if($e.Current.Name -like "*$text*"){ $found=$e.Current.Name; ClickOn $e; return "chose $found" } }; throw "no entry with $text" }
try {
  Start-Sleep -Seconds 3
  Press 'Analyse of may'; Choose 'Tool:' 'Convert heights'; Start-Sleep 1; [Shot]::Save($h,"$Out\unnamed.png")
  Choose 'They count from:' $ellipsoid; Choose-Like 'Convert to:' ': France'; Start-Sleep 1; [Shot]::Save($h,"$Out\download.png")
  "asks before a download: $([bool](Find 'Download and write to a file'))"
  Choose 'Convert to:' $sea; Start-Sleep 1; [Shot]::Save($h,"$Out\ready.png"); Write-It 'sea'; [Shot]::Save($h,"$Out\sea.png")
  Choose 'Layer:' 'sea'; Start-Sleep 1; Choose 'Convert to:' $ellipsoid; Write-It 'back'
  Choose 'Tool:' 'Cut and fill'; Start-Sleep 1; Choose 'After:' 'sea'; Start-Sleep 2; [Shot]::Save($h,"$Out\mismatch.png")
  "offers to convert: $([bool](Find 'Convert the heights'))"
  Press 'Leave them as they are'; Start-Sleep 1; [Shot]::Save($h,"$Out\left.png")
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
