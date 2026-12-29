# The look and the keyboard: sets the theme and the size in "Settings", goes through the window with Tab, makes it narrow, opens the picker of a
# colour, and starts the program again to see that the theme and the size are kept. $File is a layer of features. Run from the repository root.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File)
. (Join-Path $PSScriptRoot 'drive-window.ps1')
function Focused { $e=$w.FindFirst($T::Descendants,(New-Object Windows.Automation.PropertyCondition($A::HasKeyboardFocusProperty,$true))); if($e){$e.Current.Name}else{'nothing'} }
try {
  Start-Sleep -Seconds 3
  $name=[IO.Path]::GetFileNameWithoutExtension($File)
  $null=Press 'File'; $null=Press 'Settings'; Start-Sleep 1
  Choose 'Theme:' 'Light'; Start-Sleep 1; Choose 'Size:' '125 %'; Start-Sleep 1; [Shot]::Save($h,"$Out\look-settings.png"); $null=Press 'Close'; Start-Sleep 1
  $null=Press "Style of $name"; Start-Sleep 2
  ClickOn (Find 'Colour of the layer'); Start-Sleep 1; [Shot]::Save($h,"$Out\look-picker.png"); [Shot]::Key($h,0x1B); Start-Sleep 1
  $passed=@(); for($i=0;$i -lt 60;$i++){ [Shot]::Key($h,0x09); Start-Sleep -Milliseconds 500; $now=Focused; $passed+=$now; if($now -eq 'Map'){break} }
  "tab: $($passed -join ' | ')"; [Shot]::Save($h,"$Out\look-ring.png")
  [Shot]::Size($h,900,700); Start-Sleep 2; [Shot]::Save($h,"$Out\look-narrow.png")
  $p.CloseMainWindow()|Out-Null; if(-not $p.WaitForExit(6000)){ throw 'it did not close' }; 'first exit code 0x{0:X}' -f $p.ExitCode
  $p=Start-Process (Join-Path $PWD 'target\release\geotiffy.exe') -ArgumentList "`"$File`"" -PassThru; $null=$p.Handle; [Shot]::Program=$p.Id
  for($i=0;$i -lt 200 -and $p.MainWindowTitle -ne 'Geotiffy';$i++){ Start-Sleep -Milliseconds 50; $p.Refresh() }
  $h=$p.MainWindowHandle; $w=$A::FromHandle($h); Start-Sleep 3; [Shot]::Save($h,"$Out\look-again.png")
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
