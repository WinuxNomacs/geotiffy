# The toolbar's menus and the list of tools: opens a raster, captures the menus "Measure" and "View" with its backgrounds, then the list
# "Tool:" with its headings, a search in it, and a search for what the map has no layer for. Run from the repository root.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File)
. (Join-Path $PSScriptRoot 'drive-window.ps1')
function Type-Text($text){ foreach($letter in $text.ToCharArray()){ [Shot]::Key($h,[int][char]::ToUpper($letter)) }; Start-Sleep -Milliseconds 500 }
try {
  Start-Sleep -Seconds 3
  $name=[IO.Path]::GetFileNameWithoutExtension($File)
  Press 'Measure on the map'; [Shot]::Save($h,"$Out\toolbar-measure.png"); [Shot]::Key($h,0x1B)
  Press 'View'; Press 'Background'; [Shot]::Save($h,"$Out\toolbar-view.png"); [Shot]::Key($h,0x1B)
  Press "Analyse of $name"; Start-Sleep 1
  $list=New-Object Windows.Automation.AndCondition((New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty,[Windows.Automation.ControlType]::ComboBox)),(New-Object Windows.Automation.PropertyCondition($A::NameProperty,'Tool:')))
  ClickOn $w.FindFirst($T::Descendants,$list); Start-Sleep 1; [Shot]::Save($h,"$Out\tools.png")
  Type-Text 'polyg'; [Shot]::Save($h,"$Out\tools-found.png")
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
