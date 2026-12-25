# Two views in the real window: opens the file, splits the map beside, puts the first view in 3D, makes the views follow each
# other, puts the second in use with a click, splits below instead, gives the second view a map theme, and closes the first.
# Captures each step. Run from the repository root. With -Warp it draws with WARP, the software renderer of Windows.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File, [switch]$Warp)
if ($Warp) { $env:WGPU_ADAPTER_NAME = 'Microsoft Basic Render Driver' }
. (Join-Path $PSScriptRoot 'drive-window.ps1')
# Every widget of a name, the first view's first: the left one, or the upper one.
function Find-All($n) {
  $c = New-Object Windows.Automation.PropertyCondition($A::NameProperty, $n)
  $all = @($w.FindAll($T::Descendants, $c))
  if (-not $all) { throw "not found: $n" }
  $all | Sort-Object { $_.Current.BoundingRectangle.X + $_.Current.BoundingRectangle.Y }
}
function Middle($e) { $r = $e.Current.BoundingRectangle; [Shot]::Inside($h, [int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2)) }
try {
  Start-Sleep -Seconds 3
  Press 'Split'; Press 'Beside'; Start-Sleep 2; [Shot]::Save($h, "$Out\views-beside.png")
  "maps: $(@(Find-All 'Map').Count), bars: $(@(Find-All 'Close this view').Count)"
  # The first view, still in use, goes 3D; the flat one beside it marks its camera once they follow each other.
  Press '3D'; Start-Sleep 4; [Shot]::Save($h, "$Out\views-3d.png")
  (Find-All 'Follow the other view')[0].GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle(); Start-Sleep 2
  [Shot]::Save($h, "$Out\views-following.png")
  # A click in the second view puts it in use: the frame moves there.
  $second = Middle (Find-All 'Map')[1]; Click $second.X $second.Y; Start-Sleep 2; [Shot]::Save($h, "$Out\views-in-use.png")
  Press 'Split'; Press 'Below'; Start-Sleep 3; [Shot]::Save($h, "$Out\views-below.png")
  # A map theme that hides the hills, for the second view only.
  Press 'More for the panel Layers'; Press 'Themes'; Press 'Show hills'; Press 'New theme'; Start-Sleep -Milliseconds 300; [Shot]::Key($h, 0x0D)
  Press 'Show hills'; Press 'Done'; Start-Sleep 1
  # The label beside a list has its name too: the lists alone.
  $lists = @(Find-All 'Theme:' | Where-Object { $_.Current.ControlType -eq [Windows.Automation.ControlType]::ComboBox })
  "theme lists: $($lists.Count)"; ClickOn $lists[1]; Start-Sleep -Milliseconds 500; ClickOn (Find 'Theme 1'); Start-Sleep 3
  [Shot]::Save($h, "$Out\views-theme.png")
  (Find-All 'Close this view')[0].GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); Start-Sleep 3
  [Shot]::Save($h, "$Out\views-closed.png")
  "maps after closing: $(@(Find-All 'Map').Count)"
}
finally { Stop-It }
