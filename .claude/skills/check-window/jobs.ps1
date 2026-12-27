# How many clicks and fields each of a surveyor's six jobs takes, from its layers on the map to the file handed over, as the window is.
# Run from the repository root with -Job accuracy, stockpiles, change, ground, cad or page (or drawn: stockpiles whose outlines are drawn, or corrected: ground whose marks are corrected), and -Files the folder of make_jobs.py. Each
# job has a folder of its own as -Out, so that several can run at once. A choice from a list is two clicks. Naming the file is counted apart.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$Files, [Parameter(Mandatory)][string]$Job)
$project=$Job; if($Job -eq 'drawn'){ $project='stockpiles' }; if($Job -eq 'corrected'){ $project='ground' }; $File=(Resolve-Path "$Files\$project.geotiffy").Path; $Out=(Resolve-Path $Out).Path
. (Join-Path $PSScriptRoot 'drive-window.ps1')
$script:clicks=0; $script:fields=0; $script:named=0
function P($n,$wait=1){ $null=Press $n; $script:clicks++; Start-Sleep -Milliseconds (700*$wait) }
function C($list,$entry){ $null=Choose $list $entry; $script:clicks+=2; Start-Sleep 1 }
# A layer from a list. Its name is in the panel "Layers" too, so the last button of that name is taken.
function L($list,$layer){ $is={ param($kind,$name) New-Object Windows.Automation.AndCondition((New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty,$kind)),(New-Object Windows.Automation.PropertyCondition($A::NameProperty,$name))) }
  ClickOn $w.FindFirst($T::Descendants,(& $is ([Windows.Automation.ControlType]::ComboBox) $list)); $all=$w.FindAll($T::Descendants,(& $is ([Windows.Automation.ControlType]::Button) $layer))
  if($all.Count -eq 0){ throw "no layer $layer in $list" }; ClickOn $all[$all.Count-1]; $script:clicks+=2; Start-Sleep 1 }
function F($field,$text){ $null=Enter-Number $field $text; $script:fields++; Start-Sleep 1 }
function M($x,$y){ Click $x $y; $script:clicks++ }
# A place on the map, as fractions of the part of the window between the panels.
function At($across,$down){ $r=(Find 'Map').Current.BoundingRectangle; [Shot]::Inside($h,[int]($r.X+$r.Width*$across),[int]($r.Y+$r.Height*$down)) }
function Name-It($title,$name,$wait=4){ Start-Sleep 2; if(-not [Shot]::SaveAs($title,"$Out\$name")){ throw "no dialog $title" }; $script:named++; Start-Sleep $wait }
# The panel of a layer. Its row has the button when the layer is chosen, as the one on top is at first.
function Panel($layer,$panel){ $button=New-Object Windows.Automation.PropertyCondition($A::NameProperty,"$panel of $layer")
  if(-not $w.FindFirst($T::Descendants,$button)){ P "Layer $layer" }; P "$panel of $layer" }
function Tool($layer,$tool){ Panel $layer 'Analyse'; C 'Tool:' $tool }
try {
  Start-Sleep -Seconds 3
  switch($Job){
    'accuracy' { P 'Jobs'; P 'Check accuracy' 3; [Shot]::Save($h,"$Out\asked.png"); F 'Largest RMSE allowed:' '0.05'; P 'Check' 2; P 'Save the report'; Name-It 'Save report' 'result' }
    'stockpiles' { P 'Jobs'; [Shot]::Save($h,"$Out\jobs.png"); P 'Measure stockpiles' 2; [Shot]::Save($h,"$Out\asked.png"); F 'Density:' '1.6'; P 'Measure' 3; P 'Save the report'; Name-It 'Save report' 'result' }
    # Two piles, one after the other, then "Done".
    'drawn' { P 'Jobs'; P 'Measure stockpiles' 2; P 'Step 2: The piles'; P 'Draw on the map'
      foreach($left in 0.2,0.55){ foreach($at in @(@(0,0.3),@(0.2,0.3),@(0.2,0.6),@(0,0.6))){ $to=At ($left+$at[0]) $at[1]; M $to.X $to.Y; Start-Sleep -Milliseconds 700 }; [Shot]::Key($h,0x0D); $script:clicks++; Start-Sleep 1 }
      [Shot]::Save($h,"$Out\drawn.png"); P 'Done'; F 'Density:' '1.6'; P 'Measure' 3; [Shot]::Save($h,"$Out\measured.png")
      P 'Save the outlines as a layer'; Name-It 'Save the outlines' 'outlines'; [Shot]::Save($h,"$Out\saved.png"); P 'Measure' 3; P 'Save the report'; Name-It 'Save report' 'result' }
    'change' {
      P 'Jobs'; P 'Compare two surveys' 2; P 'Later june' 5; [Shot]::Save($h,"$Out\shifted.png")
      P 'Line them up'; Name-It 'Write to a file' 'lined-up' 8; [Shot]::Save($h,"$Out\lined-up.png")
      P 'Measure' 4; P 'Save the report'; Name-It 'Save report' 'result' }
    'ground' {
      P 'Jobs'; P 'Clean to bare ground' 2; [Shot]::Save($h,"$Out\asked.png"); P 'Find it' 4; [Shot]::Save($h,"$Out\found.png")
      P 'Go on'; P 'Write the ground'; Name-It 'Write to a file' 'result' 5 }
    # The same, with one house taken for ground by hand.
    'corrected' {
      P 'Jobs'; P 'Clean to bare ground' 2; P 'Find it' 4; P 'Unmark'; [Shot]::Save($h,"$Out\brush.png")
      # Strokes of one click each: a drag is lost while the real mouse is elsewhere.
      foreach($at in @(@(0.47,0.385),@(0.53,0.385),@(0.47,0.425),@(0.53,0.425))){ $to=At $at[0] $at[1]; M $to.X $to.Y; Start-Sleep 1 }
      [Shot]::Save($h,"$Out\painted.png"); P 'Go on'; P 'Write the ground'; Name-It 'Write to a file' 'result' 5 }
    'cad' {
      P 'Jobs'; P 'Contours and sections for CAD' 3; [Shot]::Save($h,"$Out\asked.png"); P 'Write the contours'; Name-It 'Write to a file' 'contours' 5
      P 'Draw a line'; [Shot]::Save($h,"$Out\written.png"); $from=At 0.3 0.5; M $from.X $from.Y; $to=At 0.7 0.5; M $to.X $to.Y; [Shot]::Key($h,0x0D); $script:clicks++; Start-Sleep 4
      P 'Save as DXF'; Name-It 'Save as DXF' 'result' }
    'page' {
      P 'Layouts'; P 'Add' 3
      foreach($i in @(@('Legend',0.8,0.6),@('Scale bar',0.2,0.9),@('North arrow',0.9,0.15),@('Text',0.4,0.1))){
        P $i[0]; $r=(Find 'The page').Current.BoundingRectangle; $width=[Math]::Min($r.Width-72,($r.Height-72)*297/210); $height=$width*210/297
        $at=[Shot]::Inside($h,[int]($r.X+($r.Width-$width)/2+$width*$i[1]),[int]($r.Y+($r.Height-$height)/2+$height*$i[2])); M $at.X $at.Y; Start-Sleep 1 }
      $script:fields++ # The words of the title, which the script does not type.
      P 'Export'; P "Export$([char]0x2026)"; Name-It 'Export the layout' 'result' 5 }
    default { throw "no job $Job" } }
  [Shot]::Save($h,"$Out\end.png")
  "$Job`: $clicks clicks, $fields fields, $named files named; result: $((Get-ChildItem $Out -Filter 'result*').Name -join ', ')"
} catch { "FAILED $Job after $clicks clicks: $_"; [Shot]::Save($h,"$Out\failed.png") } finally {
  $p.CloseMainWindow()|Out-Null; Start-Sleep 1
  if(-not $p.HasExited){ foreach($n in 'Close without saving','Don''t save'){ $e=$w.FindFirst($T::Descendants,(New-Object Windows.Automation.PropertyCondition($A::NameProperty,$n))); if($e){ $null=Press $n } } }
  if($p.WaitForExit(4000)){ 'exit code 0x{0:X}' -f $p.ExitCode } else { Stop-It } }
