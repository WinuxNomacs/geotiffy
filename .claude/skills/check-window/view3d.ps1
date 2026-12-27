# The 3D view in the real window: opens the file, presses "3D", and captures the view as it loads, after keys that move, turn,
# tilt and zoom, after the compass and "Light", after a drag, after a click for the values and a measured line on the ground, smaller
# and larger, and back in 2D, with each background, and with the water of "Fill with water" and what an eye sees there. With -Lifted (a file of make_lifted.py) it opens that too after the measured line, captures it above the
# ground, and saves the project lifted.geotiffy beside it, for lifted-wsl.sh. With -Warp it draws with WARP,
# the software renderer of Windows, in place of the graphics card. Run from the repository root.
# The drag goes through even while the real mouse is elsewhere, but hover and the wheel do not: Windows says at once that the
# mouse has left the window. Keys are sent to the window, which leaves the real mouse and keyboard alone.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File, [string]$Lifted, [switch]$Warp)
if ($Warp) { $env:WGPU_ADAPTER_NAME = 'Microsoft Basic Render Driver' }
. (Join-Path $PSScriptRoot 'drive-window.ps1')
function Keys($key, $times) { for ($i = 0; $i -lt $times; $i++) { [Shot]::Key($h, $key); Start-Sleep -Milliseconds 150 } }
try {
  Start-Sleep -Seconds 3
  Press '3D'; Start-Sleep 1; [Shot]::Save($h, "$Out\3d-loading.png")
  Start-Sleep 3; [Shot]::Save($h, "$Out\3d.png")
  # A button pressed through the accessibility interface keeps the keys, and a click on the map takes them back.
  $map = Find 'Map'; $r = $map.Current.BoundingRectangle
  $c = [Shot]::Inside($h, [int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2))
  Click $c.X $c.Y
  # Each background, tilted until the horizon shows, then the grid again and tilted back. First, while no button holds the keys.
  Keys 0x21 6; Start-Sleep 2
  foreach ($kind in 'Sky', 'Deep space', 'Plain', 'Colour', 'Grid') { Press 'View'; Press 'Background'; Press $kind; [Shot]::Key($h, 0x1B); Start-Sleep 2; [Shot]::Save($h, "$Out\3d-background-$kind.png") }
  Click $c.X $c.Y; Keys 0x22 6; Start-Sleep 2
  # Q turns, Page Up tilts towards the horizon, + goes nearer, and the up arrow ahead.
  Keys 0x51 2; Start-Sleep 2; [Shot]::Save($h, "$Out\3d-turned.png")
  Press 'Turn north up'; Start-Sleep 2; [Shot]::Save($h, "$Out\3d-north.png")
  Press 'Light'; Start-Sleep 2; [Shot]::Save($h, "$Out\3d-unlit.png")
  Press 'Light'; ClickOn (Find 'Map')
  Keys 0x21 4; Start-Sleep 2; [Shot]::Save($h, "$Out\3d-tilted.png")
  Keys 0xBB 2; Start-Sleep 3; [Shot]::Save($h, "$Out\3d-nearer.png")
  Keys 0x26 2; Start-Sleep 3; [Shot]::Save($h, "$Out\3d-ahead.png")
  [Shot]::Drag($h, $c.X, $c.Y, $c.X + 200, $c.Y + 100); Start-Sleep 2; [Shot]::Save($h, "$Out\3d-dragged.png")
  Keys 0x24 1; Start-Sleep 2; [Shot]::Save($h, "$Out\3d-home.png")
  # Below the middle, on the hills: the values there, and a line measured over them, finished with Enter.
  Click $c.X ($c.Y + 120); Start-Sleep 2; [Shot]::Save($h, "$Out\3d-values.png")
  Press 'Measure on the map'; Press 'Measure length'
  foreach ($by in @(-150, 0, 150)) { Click ($c.X + $by) ($c.Y + 80 + [math]::Abs($by) / 3) }
  Keys 0x0D 1; Start-Sleep 2; [Shot]::Save($h, "$Out\3d-measured.png")
  Press 'Measure on the map'; Press 'Measure length'
  # "Fill with water" below the middle of the map, which the panel "Chart" makes smaller, and the panels closed again.
  Press 'Layer hills'; Press 'Analyse of hills'; Choose 'Tool:' 'Fill with water'; Start-Sleep 2
  $r = (Find 'Map').Current.BoundingRectangle
  $below = [Shot]::Inside($h, [int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2))
  Click $below.X ($below.Y + 60); Start-Sleep 4; [Shot]::Save($h, "$Out\3d-water.png")
  # "Viewshed" has no chart, and closes its panel: the map is larger again.
  Choose 'Tool:' 'Viewshed'; Start-Sleep 1; $r = (Find 'Map').Current.BoundingRectangle
  $below = [Shot]::Inside($h, [int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2))
  Click $below.X ($below.Y + 60); Start-Sleep 4; [Shot]::Save($h, "$Out\3d-viewshed.png")
  Press 'Close the panel Analyse'; Start-Sleep 1
  if ($Lifted) {
    $Lifted = (Resolve-Path $Lifted).Path
    Press 'File'; Press 'Open'; Start-Sleep -Seconds 2
    if (-not [Shot]::SaveAs('Open files', $Lifted)) { throw 'no dialog to open a file with' }
    Start-Sleep 4; [Shot]::Save($h, "$Out\3d-lifted.png")
    $project = Join-Path (Split-Path $Lifted) 'lifted'
    Remove-Item "$project.geotiffy" -ErrorAction SilentlyContinue
    Press 'File'; Press 'Save project'; Start-Sleep -Seconds 2
    if (-not [Shot]::SaveAs('Save the project', $project)) { throw 'no dialog to save a project with' }
    Start-Sleep -Seconds 2; "lifted.geotiffy exists: $(Test-Path "$project.geotiffy")"
  }
  [Shot]::Size($h, 900, 600); Start-Sleep 2; [Shot]::Save($h, "$Out\3d-small.png")
  [Shot]::Size($h, 1900, 1150); Start-Sleep 2; [Shot]::Save($h, "$Out\3d-large.png")
  Press '3D'; Start-Sleep 2; [Shot]::Save($h, "$Out\3d-off.png")
} catch { "FAILED: $_"; [Shot]::Save($h, "$Out\failed.png") } finally {
  if ($p.HasExited) { 'exit code 0x{0:X}' -f $p.ExitCode } else { Stop-It }
}
