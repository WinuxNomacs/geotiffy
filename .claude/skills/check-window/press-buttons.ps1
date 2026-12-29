# Presses buttons in the real window, also the one that opens the file dialog, clicks on the map, and saves a picture as
# $Out\saved.png. Captures each step. Run from the repository root.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File)
. (Join-Path $PSScriptRoot 'drive-window.ps1')
try {
  Start-Sleep -Seconds 2
  Click 1200 700; [Shot]::Save($h,"$Out\values.png"); 'clicked on the map'
  # Drawn up to the scale it is at, then hidden from a closest scale farther than that, and drawn again at every scale.
  Press 'More for hills'; Press 'Scales'; Press 'Farthest: now'; Start-Sleep 1; [Shot]::Save($h,"$Out\scales.png")
  Press 'Every scale'; Enter-Number 'Closest: 1:' '1000000'; Start-Sleep 1; [Shot]::Save($h,"$Out\scales-out.png")
  Press 'Every scale'; Press 'Done'
  # A new group, named at once (Enter keeps its name), folded and opened; then a map theme, kept as the map is now.
  Press 'More for the panel Layers'; Press 'New group'; Start-Sleep -Milliseconds 300; [Shot]::Key($h,0x0D); Start-Sleep 1
  [Shot]::Save($h,"$Out\groups.png"); Press 'Fold Group'; Press 'Open Group'
  Press 'More for the panel Layers'; Press 'Themes'; Press 'New theme'; Start-Sleep -Milliseconds 300; [Shot]::Key($h,0x0D)
  Start-Sleep 1; [Shot]::Save($h,"$Out\themes.png"); Press 'Theme Theme 1'; Press 'Done'
  Press 'Layer hills'; Press 'Style of hills'; Choose 'Colours:' 'batlow'; Choose 'Range:' 'Lowest to highest'; [Shot]::Save($h,"$Out\style.png")
  Press 'Shade the relief'; [Shot]::Save($h,"$Out\shaded.png")
  foreach($kind in 'Classes','Unique values','Relief (hillshade)'){ Choose 'Show as:' $kind; Start-Sleep 1; [Shot]::Save($h,"$Out\as-$kind.png") }
  ClickOn (Find 'Finishing'); Start-Sleep 1; [Shot]::Save($h,"$Out\finishing.png"); Press 'Save'; Start-Sleep 1
  "style file exists: $(Test-Path "$File.style.json")"; [Shot]::Save($h,"$Out\kept.png"); Remove-Item "$File.style.json"; Press 'Close'
  Remove-Item "$Out\mine.json" -ErrorAction SilentlyContinue; $mine=Join-Path (Resolve-Path $Out) 'mine'
  Press 'Save as'; Start-Sleep -Seconds 2; if(-not [Shot]::SaveAs('Save the style', $mine)){ throw 'no dialog to save a style with' }
  Start-Sleep -Seconds 2; "style saved elsewhere: $(Test-Path "$mine.json")"; Press 'Close'; Choose 'Show as:' 'Classes'
  Press 'Load'; Start-Sleep -Seconds 2; if(-not [Shot]::SaveAs('Load a style', "$mine.json")){ throw 'no dialog to load a style with' }
  Start-Sleep -Seconds 2; [Shot]::Save($h,"$Out\loaded.png")
  # Classes have a range, from which the tool for contours takes its distance.
  Choose 'Show as:' 'Classes'
  Press 'Close the panel Style'
  Press 'Layer hills'; Press 'Export of hills'; Start-Sleep 1; [Shot]::Save($h,"$Out\export.png")
  Choose 'Keep:' 'A drawn rectangle'; Click 900 500; Click 1300 800; Start-Sleep 1
  [Shot]::Save($h,"$Out\export-rectangle.png"); Remove-Item "$Out\exported.tif" -ErrorAction SilentlyContinue
  Press 'Export to a file'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Export to a file', (Join-Path (Resolve-Path $Out) 'exported'))){ throw 'no dialog to export with' }
  Start-Sleep -Seconds 2; "exported.tif exists: $(Test-Path "$Out\exported.tif")"; [Shot]::Save($h,"$Out\exported.png")
  Choose 'Keep:' 'Everything'; Choose 'Use:' 'Several layers, merged'; Start-Sleep 1; [Shot]::Save($h,"$Out\merge.png")
  Remove-Item "$Out\merged.tif" -ErrorAction SilentlyContinue; Press 'Export to a file'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Export to a file', (Join-Path (Resolve-Path $Out) 'merged'))){ throw 'no dialog to merge with' }
  Start-Sleep -Seconds 2; "merged.tif exists: $(Test-Path "$Out\merged.tif")"; [Shot]::Save($h,"$Out\merged.png")
  Press 'Close the panel Export'
  Press 'Layer hills'; Press 'Analyse of hills'; Start-Sleep 1
  $chart=(Find 'Histogram of hills').Current.BoundingRectangle; $at=[Shot]::Inside($h,[int]($chart.X+$chart.Width/3),[int]($chart.Y+$chart.Height/2))
  [Shot]::Move($h,$at.X,$at.Y); Start-Sleep -Milliseconds 300; [Shot]::Save($h,"$Out\histogram.png")
  Choose 'Tool:' 'Profile along a line'; Click 900 300; Click 1300 450; Press 'Measure on the map'; Press 'Measure area'; Press 'Measure on the map'; Press 'Measure area'
  # The corners lie on the map, left of the panel "Analyse".
  Press 'Draw a line'; Click 900 300; Click 1300 450; Click 1350 300; Start-Sleep 1
  [Shot]::Move($h,$at.X,$at.Y); Start-Sleep -Milliseconds 300; [Shot]::Save($h,"$Out\profile.png")
  Press 'Line of sight'; Start-Sleep 1; [Shot]::Move($h,$at.X,$at.Y); Start-Sleep -Milliseconds 300; [Shot]::Save($h,"$Out\sight.png")
  Choose 'Tool:' 'Count values'; Press 'Count'; Start-Sleep 1; [Shot]::Save($h,"$Out\counted.png")
  # The tool begins with drawing. Enter ends the outline: the two clicks of a double-click were sometimes lost.
  Choose 'Tool:' 'Volume'; Click 900 250; Click 1300 250; Click 1300 500; Click 900 500; [Shot]::Key($h,0x0D); Start-Sleep 1
  Press 'Measure'; Start-Sleep 1; [Shot]::Save($h,"$Out\volume.png")
  Choose 'Tool:' 'Zones'; Choose 'Zones:' 'Drawn outlines'; Press 'Sum up'; Start-Sleep 1; [Shot]::Save($h,"$Out\zones.png")
  Choose 'Tool:' 'Fill with water'; Click 1100 600; Start-Sleep 2; [Shot]::Save($h,"$Out\water.png")
  # A click keeps the eye there. It cannot follow the pointer from here: Windows says at once that the mouse has left the window.
  Choose 'Tool:' 'Viewshed'; Click 1100 600; Start-Sleep 3; [Shot]::Save($h,"$Out\viewshed.png")
  Choose 'Show:' 'How high a thing must be to be seen'; Start-Sleep 1; [Shot]::Save($h,"$Out\viewshed-heights.png")
  Choose 'Tool:' 'Calculate'; Press 'Functions'; [Shot]::Save($h,"$Out\functions.png"); Press 'sqrt(a)'; Press 'Use the values of hills'
  ClickOn (Find 'Area, pixels and storage'); Start-Sleep 1; [Shot]::Save($h,"$Out\calculate.png"); ClickOn (Find 'Area, pixels and storage')
  Remove-Item "$Out\roots.tif" -ErrorAction SilentlyContinue; Press 'Write to a file'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Write to a file', (Join-Path (Resolve-Path $Out) 'roots'))){ throw 'no dialog to write with' }
  Start-Sleep -Seconds 2; "roots.tif exists: $(Test-Path "$Out\roots.tif")"; [Shot]::Save($h,"$Out\calculated.png")
  Choose 'Tool:' 'Reclassify'; Press 'Add a row'; Press 'Add a row'; [Shot]::Save($h,"$Out\reclassify.png")
  Choose 'Tool:' 'Remove small patches'; Start-Sleep 1; [Shot]::Save($h,"$Out\patches.png")
  Choose 'Tool:' 'Colours of the style'; Start-Sleep 1; [Shot]::Save($h,"$Out\colours.png")
  Choose 'Tool:' 'Contours'; Choose 'File:' 'DXF, for CAD'; Start-Sleep 1; [Shot]::Save($h,"$Out\contours.png")
  Remove-Item "$Out\lines.dxf" -ErrorAction SilentlyContinue; Press 'Write to a file'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Write to a file', (Join-Path (Resolve-Path $Out) 'lines'))){ throw 'no dialog to write lines with' }
  Start-Sleep -Seconds 3; "lines.dxf exists: $(Test-Path "$Out\lines.dxf")"; [Shot]::Save($h,"$Out\drawn.png"); Press 'Close'
  # The heights are fractions, which form no polygons: the job says so, and writes nothing.
  Choose 'Tool:' 'Polygons'; Start-Sleep 1; [Shot]::Save($h,"$Out\polygons.png"); Press 'Write to a file'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Write to a file', (Join-Path (Resolve-Path $Out) 'areas'))){ throw 'no dialog to write polygons with' }
  Start-Sleep -Seconds 2; "areas.gpkg exists: $(Test-Path "$Out\areas.gpkg")"; [Shot]::Save($h,"$Out\refused.png")
  # Another layer of the same hills: the shift it finds is none, or says why there is none.
  Choose 'Tool:' 'Line up'; Start-Sleep -Seconds 3; [Shot]::Save($h,"$Out\lineup.png")
  # The hills since another layer: the totals, the change on the map, and its areas written to a file that becomes a layer.
  Choose 'Tool:' 'Cut and fill'; Press 'Measure'
  # It took 9 seconds once on a busy machine, where a wait of 3 stopped the script: wait for its result instead, up to a minute.
  $shown=New-Object Windows.Automation.PropertyCondition($A::NameProperty,'Show the change on the map'); $since=Get-Date
  while(-not $w.FindFirst($T::Descendants,$shown) -and ((Get-Date)-$since).TotalSeconds -lt 60){ Start-Sleep -Milliseconds 250 }
  Start-Sleep 1; [Shot]::Save($h,"$Out\cut-and-fill.png")
  Press 'Show the change on the map'; Start-Sleep -Seconds 2; [Shot]::Save($h,"$Out\change.png")
  Remove-Item "$Out\changes.gpkg" -ErrorAction SilentlyContinue; Press 'Write the areas'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Write to a file', (Join-Path (Resolve-Path $Out) 'changes'))){ throw 'no dialog to write areas with' }
  Start-Sleep -Seconds 3; "changes.gpkg exists: $(Test-Path "$Out\changes.gpkg")"; [Shot]::Save($h,"$Out\numbered.png")
  Choose 'Tool:' 'Terrain'; Choose 'Find:' 'Hillshade'; Start-Sleep 1; [Shot]::Save($h,"$Out\terrain.png")
  Remove-Item "$Out\shade.tif" -ErrorAction SilentlyContinue; Press 'Write to a file'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Write to a file', (Join-Path (Resolve-Path $Out) 'shade'))){ throw 'no dialog to write the terrain with' }
  Start-Sleep -Seconds 3; "shade.tif exists: $(Test-Path "$Out\shade.tif")"; [Shot]::Save($h,"$Out\shade.png")
  Choose 'Tool:' 'Around each pixel'; Choose 'Find:' 'Median'; Enter-Number 'Within:' '40'; Start-Sleep 1; [Shot]::Save($h,"$Out\around.png")
  Remove-Item "$Out\median.tif" -ErrorAction SilentlyContinue; Press 'Write to a file'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Write to a file', (Join-Path (Resolve-Path $Out) 'median'))){ throw 'no dialog to write the median with' }
  Start-Sleep -Seconds 3; "median.tif exists: $(Test-Path "$Out\median.tif")"; [Shot]::Save($h,"$Out\median.png")
  # What stands on the ground: nothing on these smooth hills, so the window says so in a message and writes no mask.
  Choose 'Tool:' 'What is not ground'; Start-Sleep 1; [Shot]::Save($h,"$Out\not-ground.png")
  Remove-Item "$Out\mask.tif" -ErrorAction SilentlyContinue; Press 'Write to a file'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Write to a file', (Join-Path (Resolve-Path $Out) 'mask'))){ throw 'no dialog to write the mask with' }
  Start-Sleep -Seconds 3; "mask.tif exists: $(Test-Path "$Out\mask.tif")"; [Shot]::Save($h,"$Out\mask.png")
  # The way of water from a place: the first click works out the flow, and the second keeps the way there, which becomes a
  # layer. The second goes a pixel aside: the window takes no click where the pointer has not moved since the last one.
  Choose 'Tool:' 'Water flow'; Choose 'Heights:' 'hills'; Click 1100 600; Start-Sleep -Milliseconds 100; Click 1101 600; Start-Sleep 6
  [Shot]::Save($h,"$Out\downhill.png"); Remove-Item "$Out\way.gpkg" -ErrorAction SilentlyContinue; Press 'Make a file'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Make a file', (Join-Path (Resolve-Path $Out) 'way'))){ throw 'no dialog to write the way of the water with' }
  Start-Sleep -Seconds 3; "way.gpkg exists: $(Test-Path "$Out\way.gpkg")"; [Shot]::Save($h,"$Out\way.png")
  # What drains to a place, outlined.
  Choose 'Ask:' 'What drains to here?'; Click 1100 600; Start-Sleep 2; [Shot]::Save($h,"$Out\watershed.png")
  # Where water runs over the hills: the drained area, which becomes a layer on top, light on the slopes and dark blue in the valleys.
  Choose 'Ask:' 'Make files'; Choose 'Heights:' 'hills'; Start-Sleep 1; [Shot]::Save($h,"$Out\flow.png")
  Remove-Item "$Out\drained.tif" -ErrorAction SilentlyContinue; Press 'Write to a file'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Write to a file', (Join-Path (Resolve-Path $Out) 'drained'))){ throw 'no dialog to write the flow with' }
  Start-Sleep -Seconds 3; "drained.tif exists: $(Test-Path "$Out\drained.tif")"; [Shot]::Save($h,"$Out\drained.png")
  # The streams of the hills as lines on top, darker as their order rises.
  Choose 'Make:' 'Streams'; Choose 'Heights:' 'hills'; Start-Sleep 1; [Shot]::Save($h,"$Out\streams-tool.png")
  Remove-Item "$Out\streams.gpkg" -ErrorAction SilentlyContinue; Press 'Write to a file'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Write to a file', (Join-Path (Resolve-Path $Out) 'streams'))){ throw 'no dialog to write the streams with' }
  Start-Sleep -Seconds 3; "streams.gpkg exists: $(Test-Path "$Out\streams.gpkg")"; [Shot]::Save($h,"$Out\streams.png")
  Press 'Close the panel Analyse'
  Press 'Measure on the map'; Press 'Measure area'; Click 900 500; Click 1300 500; Click 1300 800; [Shot]::Move($h,900,800); Start-Sleep -Milliseconds 400
  [Shot]::Save($h,"$Out\area.png"); Press 'Measure on the map'; Press 'Measure area'
  Press 'Measure on the map'; Press 'Measure length'; Click 900 500; Click 1300 500; Click 1300 800; Start-Sleep -Milliseconds 400
  [Shot]::Save($h,"$Out\length.png"); Press 'Measure on the map'; Press 'Measure length'
  # Each background behind the hills, then the grid again.
  foreach($kind in 'Sky','Deep space','Plain','Colour','Grid'){ Press 'View'; Press 'Background'; Press $kind; [Shot]::Key($h, 0x1B); Start-Sleep 1; [Shot]::Save($h,"$Out\background-$kind.png") }
  Remove-Item "$Out\saved.png" -ErrorAction SilentlyContinue
  Press 'File'; [Shot]::Save($h,"$Out\file-menu.png"); Press 'Save picture'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Save the map as a picture', (Join-Path (Resolve-Path $Out) 'saved'))){ throw 'no dialog to save with' }
  # With many layers on the map, the picture takes longer than a moment to draw.
  for($i = 0; $i -lt 30 -and -not (Test-Path "$Out\saved.png"); $i++){ Start-Sleep 1 }
  Start-Sleep -Seconds 1; "saved.png exists: $(Test-Path "$Out\saved.png")"; [Shot]::Save($h,"$Out\saved-message.png")
  Remove-Item "$Out\hills.geotiffy" -ErrorAction SilentlyContinue
  Press 'File'; Press 'Save project'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Save the project', (Join-Path (Resolve-Path $Out) 'hills'))){ throw 'no dialog to save a project with' }
  Start-Sleep -Seconds 2; "hills.geotiffy exists: $(Test-Path "$Out\hills.geotiffy")"
  Press 'File'; Press 'New'; Start-Sleep 1; [Shot]::Save($h,"$Out\new.png")
  Press 'File'; Press 'Open'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Open files', (Join-Path (Resolve-Path $Out) 'hills.geotiffy'))){ throw 'no dialog to open a project with' }
  Start-Sleep -Seconds 3; [Shot]::Save($h,"$Out\project.png")
  Press 'View'; Press 'Actual size'; [Shot]::Save($h,"$Out\actual.png")
  # The messages of the steps before have buttons "Close" too, which would be pressed in place of that of the dialog.
  $close=New-Object Windows.Automation.PropertyCondition($A::NameProperty,'Close')
  for($i=0;$i -lt 20;$i++){ $e=$w.FindFirst($T::Descendants,$close); if(-not $e){break}; $e.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); Start-Sleep -Milliseconds 300 }
  Press 'File'; Press 'About Geotiffy'; [Shot]::Save($h,"$Out\about.png"); Press 'Licences'; [Shot]::Save($h,"$Out\licences.png"); Press 'Close'
  "about closed: $(-not $w.FindFirst($T::Descendants,$close))"
  Press 'Move the panel Results'; [Shot]::Save($h,"$Out\menu.png"); Press 'Float'; [Shot]::Save($h,"$Out\float.png")
  Press 'File'; Press 'Open'; Start-Sleep -Seconds 2
  $c=New-Object Windows.Automation.PropertyCondition($A::NameProperty,'Open files')
  $d=$w.FindFirst($T::Descendants,$c); if(-not $d){$d=$A::RootElement.FindFirst($T::Children,$c)}
  if($d){ "dialog: $($d.Current.Name), process is ours: $($d.Current.ProcessId -eq $p.Id)"; $d.GetCurrentPattern([Windows.Automation.WindowPattern]::Pattern).Close(); Start-Sleep 1; 'dialog closed' } else {'no dialog found'}
  [Shot]::Save($h,"$Out\after.png")
} catch { $failed=$true; "FAILED: $_" } finally {
  if($d){ try { $d.GetCurrentPattern([Windows.Automation.WindowPattern]::Pattern).Close(); Start-Sleep 1 } catch {} }
  Stop-It
}
