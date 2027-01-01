# The panel "Findings" on the site of make_ponds.py: opens the panel, keeps the findings in a new file, adds two with clicks on the map,
# says how serious the second is and gives it a measurement beyond its limit, chooses the first by its mark, and takes a pond of the job
# "Find standing water" as a third. It then saves the report, two findings on each page, and the table, and packs the map to share into a new folder. With -Photos, the folder of make_photos.py, it adds the two photos of a visit by their places, and draws an arrow and a blur on one of them. Captures each step, and lists the file with the command at the end. Run from the repository root.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File, [string]$Photos, [int]$Wait=60)
. (Join-Path $PSScriptRoot 'drive-window.ps1')
function Is-Shown($n){ $shown=New-Object Windows.Automation.PropertyCondition($A::NameProperty,$n); $null -ne $w.FindFirst($T::Descendants,$shown) }
function Wait-For($n){ $since=Get-Date
  while(-not (Is-Shown $n)){ if(((Get-Date)-$since).TotalSeconds -gt $Wait){ throw "no $n" }; Start-Sleep -Milliseconds 100 }
  "$n after {0:n1} s" -f ((Get-Date)-$since).TotalSeconds }
function Wait-File($file){ $since=Get-Date
  while(-not (Test-Path $file)){ if(((Get-Date)-$since).TotalSeconds -gt $Wait){ throw "no $file" }; Start-Sleep -Milliseconds 200 }
  Start-Sleep 1; "$(Split-Path $file -Leaf) after {0:n1} s" -f ((Get-Date)-$since).TotalSeconds }
# A place on the map, as fractions of the part of the window between the panels.
function On-Photo($across,$down){ $r=(Find 'Photo to draw on').Current.BoundingRectangle; [Shot]::Inside($h,[int]($r.X+$r.Width*$across),[int]($r.Y+$r.Height*$down)) }
function At($across,$down){ $r=(Find 'Map').Current.BoundingRectangle; [Shot]::Inside($h,[int]($r.X+$r.Width*$across),[int]($r.Y+$r.Height*$down)) }
try {
  Start-Sleep -Seconds 3
  Press 'View'; Press 'Findings'; Wait-For 'New file of findings'; [Shot]::Save($h,"$Out\findings-empty.png")
  Remove-Item "$Out\findings.gpkg" -ErrorAction SilentlyContinue; Press 'New file of findings'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Keep the findings in', (Join-Path (Resolve-Path $Out) 'findings'))){ throw 'no dialog to keep the findings with' }
  Wait-For 'None yet.'; "findings.gpkg exists: $(Test-Path "$Out\findings.gpkg")"
  Press 'Add a finding'; Wait-For 'Click the place on the map. Esc gives up.'; $to=At 0.5 0.5; Click $to.X $to.Y; Wait-For 'Finding 1: Finding 1'
  Press 'Add a finding'; $to=At 0.3 0.7; Click $to.X $to.Y; Wait-For 'Finding 2: Finding 2'; Start-Sleep 1
  Choose 'How serious:' 'Safety hazard'; Start-Sleep 1
  Enter-Number 'Measured' '3.5'; Enter-Number 'Limit' '2'; [Shot]::Key($h, 0x0D); Start-Sleep 1
  "fails: $(Is-Shown 'It fails: the measurement is beyond the limit.')"; [Shot]::Save($h,"$Out\findings-two.png")
  # The mark of the first one chooses it.
  $to=At 0.5 0.5; Click $to.X $to.Y; Start-Sleep 1; "first chosen by its mark: $(Is-Shown 'Finding 1')"; [Shot]::Save($h,"$Out\findings-first.png")
  Press 'Jobs'; Press 'Find standing water'; Start-Sleep 1; Press 'Find the ponds'; Wait-For 'Every low spot full'; Start-Sleep 2
  Press 'Pond 2'; Start-Sleep 1; ClickOn (Find 'Confirmed'); Start-Sleep 1; Press 'On a path'; Start-Sleep 1
  Press 'Add to findings'; Wait-For 'Finding 3: Standing water'; Start-Sleep 2; [Shot]::Save($h,"$Out\findings-pond.png")
  # Photos of a visit, when make_photos.py has written them: one near the first finding, and one far from all.
  if($Photos){ $crack=Join-Path (Resolve-Path $Photos) 'crack.jpg'; $gate=Join-Path (Resolve-Path $Photos) 'gate.jpg'
    Press 'Add photos by their place'; Start-Sleep -Seconds 2
    if(-not [Shot]::SaveAs('Add photos', "`"$crack`" `"$gate`"")){ throw 'no dialog to choose the photos with' }
    Wait-For '2 photos'; Start-Sleep 1; [Shot]::Save($h,"$Out\findings-offer.png")
    Press 'Add them'; Wait-For 'Added 2 photos, 1 of them as new findings.'; Start-Sleep 2; [Shot]::Save($h,"$Out\findings-photos.png")
    "copies: $((Get-ChildItem "$Out\findings-photos" | ForEach-Object Name) -join ', ')"
    Press 'Photo gate.jpg'; Start-Sleep 2; [Shot]::Save($h,"$Out\findings-large.png")
    # Drawn on the large photo: an arrow, and a blur over its top right, which are kept beside the copy of the photo.
    Press 'Arrow'; $from=On-Photo 0.2 0.8; $to=On-Photo 0.5 0.5; [Shot]::Drag($h,$from.X,$from.Y,$to.X,$to.Y); Start-Sleep 1
    Press 'Blur'; $from=On-Photo 0.55 0.1; $to=On-Photo 0.9 0.4; [Shot]::Drag($h,$from.X,$from.Y,$to.X,$to.Y); Start-Sleep 1
    Wait-For 'Mark 2: blur'; [Shot]::Save($h,"$Out\findings-marked.png")
    "marks beside the photo: $(Test-Path "$Out\findings-photos\gate.jpg.marks")"
    Press 'Close the photo'; Start-Sleep 1 }
  # The report and the table, as the section "Report" says.
  Open-Section 'Report'; Start-Sleep 1; Scroll-To 'Save as CSV'; Choose 'On each page:' 'Two findings'; Start-Sleep 1; [Shot]::Save($h,"$Out\findings-report.png")
  Remove-Item "$Out\site-report.html","$Out\site-list.csv" -ErrorAction SilentlyContinue
  Press 'Save the report'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Save report', (Join-Path (Resolve-Path $Out) 'site-report'))){ throw 'no dialog to save the report with' }
  Wait-File "$Out\site-report.html"
  Press 'Save as CSV'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Save as CSV', (Join-Path (Resolve-Path $Out) 'site-list'))){ throw 'no dialog to save the table with' }
  Wait-File "$Out\site-list.csv"; Start-Sleep 1; [Shot]::Save($h,"$Out\findings-saved.png")
  "pages that begin anew in the report: $(([regex]::Matches((Get-Content "$Out\site-report.html" -Raw), 'class="[^"]*new-page')).Count)"
  "rows of the table: $((Get-Content "$Out\site-list.csv").Count)"
  # "Pack to share": the map, its files, the findings with their photos and the report, in one new folder.
  $pack=Join-Path (Resolve-Path $Out) 'To share'; if(Test-Path $pack){ Remove-Item -LiteralPath $pack -Recurse }
  Press 'File'; Press 'Pack to share'; Wait-For 'With the report'; Start-Sleep 3; [Shot]::Save($h,"$Out\pack.png")
  Press 'Pack the map to share'; Start-Sleep -Seconds 2
  if(-not [Shot]::SaveAs('Name a new folder for the pack', $pack)){ throw 'no dialog to name the folder of the pack with' }
  Wait-File "$pack\To share.geotiffy"; Start-Sleep 1; [Shot]::Save($h,"$Out\packed.png")
  "in the pack: $((Get-ChildItem -LiteralPath $pack -Recurse -File | ForEach-Object { $_.FullName.Substring($pack.Length+1) }) -join ', ')"
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
& (Join-Path $PWD 'target\release\geotiffy.exe') findings "$Out\findings.gpkg"
# The project of the pack names its files from its own folder: what a pack of it would hold are the files of the pack.
if(Test-Path "$Out\findings-photos\gate.jpg.marks"){ & (Join-Path $PWD 'target\release\geotiffy.exe') marks "$Out\findings-photos\gate.jpg"
  "the photo in the pack is another file than the copy here: $((Get-FileHash "$Out\To share\findings\findings-photos\gate.jpg").Hash -ne (Get-FileHash "$Out\findings-photos\gate.jpg").Hash)" }
if(Test-Path "$Out\To share\To share.geotiffy"){ & (Join-Path $PWD 'target\release\geotiffy.exe') pack "$Out\To share\To share.geotiffy" --list }
