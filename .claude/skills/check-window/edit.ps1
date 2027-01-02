# Changes pixels in the real window (a value, no data in an outline, a brush stroke, a fill, spikes found and filled, and smoothing that keeps edges), takes that back, saves it, and closes
# the window with an edit that is not saved. Works on a copy of the file in $Out. Captures each step. Run from the repository root.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File)
$copy=Join-Path (Resolve-Path $Out) 'edited.tif'; Copy-Item $File $copy -Force; $File=$copy
. (Join-Path $PSScriptRoot 'drive-window.ps1')
$hash={ (Get-FileHash $copy).Hash }; $before=& $hash
# Smoothing takes seconds, more on a busy machine, and "Save" cannot be pressed before it has ended.
function Wait-Edit { $stop=New-Object Windows.Automation.PropertyCondition($A::NameProperty,'Stop the edit')
  for($i=0;$i -lt 300 -and $w.FindFirst($T::Descendants,$stop);$i++){ Start-Sleep -Milliseconds 200 }; Start-Sleep 1 }
try {
  Start-Sleep -Seconds 2
  Press 'Layer edited'; Press 'Edit of edited'; Start-Sleep 1; [Shot]::Save($h,"$Out\edit.png")
  Click 900 600; Enter-Number 'Value:' '400'; Press 'Change the pixels'; Start-Sleep 1; [Shot]::Save($h,"$Out\edit-pixel.png")
  Choose 'Change:' 'A drawn outline'; Click 800 450; Click 1200 450; Click 1200 750; Click 800 750; [Shot]::Key($h,0x0D); Start-Sleep 1
  Choose 'They are:' 'Set to no data'; Press 'Change the pixels'; Start-Sleep 1; [Shot]::Save($h,"$Out\edit-outline.png")
  Press 'Undo'; Start-Sleep 1; [Shot]::Save($h,"$Out\edit-undone.png"); Press 'Redo'; Start-Sleep 1
  Choose 'Change:' 'A brush'; Choose 'They are:' 'Set to a value'; Enter-Number 'Value:' '400'
  [Shot]::Drag($h,500,350,1300,350); Start-Sleep 2; [Shot]::Save($h,"$Out\edit-brush.png")
  Choose 'Change:' 'A drawn rectangle'; Click 450 500; Click 650 700; Choose 'They are:' 'Filled from around them'
  Press 'Change the pixels'; Start-Sleep 2; [Shot]::Save($h,"$Out\edit-filled.png")
  Press 'Undo'; Start-Sleep 1; Press 'Smooth what is filled'; Press 'Change the pixels'; Start-Sleep 2; [Shot]::Save($h,"$Out\edit-filled-smooth.png")
  Choose 'Change:' 'The pixel that you click'; Choose 'They are:' 'Set to a value'; Click 600 950; Enter-Number 'Value:' '900'; Press 'Change the pixels'
  Choose 'Change:' 'Everything'; Choose 'They are:' 'Spikes filled from around'; Enter-Number 'Within:' '40'; Enter-Number 'Standing out by:' '50'
  Press 'Find them'; Start-Sleep 3; [Shot]::Save($h,"$Out\edit-spikes-found.png")
  Press 'Change the pixels'; Start-Sleep 3; [Shot]::Save($h,"$Out\edit-spikes-filled.png")
  Choose 'They are:' 'Smoothed, keeping edges'; Start-Sleep 1; Press 'Change the pixels'; Wait-Edit; [Shot]::Save($h,"$Out\edit-kept-edges.png")
  "file untouched before saving: $((& $hash) -eq $before)"
  Press 'Keep the old file'; Press 'Save'; Start-Sleep -Seconds 2; [Shot]::Save($h,"$Out\edit-saved.png")
  "file changed by saving: $((& $hash) -ne $before), old file kept: $(Test-Path "$Out\edited.old.tif")"
  Press 'Undo'; Start-Sleep 1; $p.CloseMainWindow()|Out-Null; Start-Sleep 2
  "window asks before it closes: $(-not $p.HasExited)"; [Shot]::Save($h,"$Out\edit-question.png")
  $saved=& $hash; Press 'Close without saving'; $null=$p.WaitForExit(6000); "file as it was saved: $((& $hash) -eq $saved)"
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally {
  Stop-It
}
