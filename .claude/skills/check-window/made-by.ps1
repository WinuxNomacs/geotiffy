# The record of how a file was made: the page "Settings" in the menu "File" with its switch, and "About this file" in the "..." menu of
# a layer made by `convert --record`. Captures each step. Run from the repository root, with -File a GeoTIFF such as make_sample.py writes.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File)
$made = Join-Path (Resolve-Path $Out) 'made.tif'
Remove-Item $made -ErrorAction SilentlyContinue
& (Join-Path $PWD 'target\release\geotiffy.exe') convert $File $made --compression lzw --record
if ($LASTEXITCODE -ne 0) { throw "convert ended with $LASTEXITCODE" }
$File = $made
. (Join-Path $PSScriptRoot 'drive-window.ps1')
try {
  Start-Sleep -Seconds 3
  Press 'File'; Press 'Settings'; Start-Sleep 1; [Shot]::Save($h,"$Out\settings.png")
  Press 'Record how files are made'; Start-Sleep 1; [Shot]::Save($h,"$Out\settings-on.png")
  Press 'Close'; Start-Sleep 1
  Press 'More for made'; Press 'About this file'; Start-Sleep 1; [Shot]::Save($h,"$Out\about-file.png")
  "record shown: $([bool](Find 'Read hills.tif'))"
  Press 'Close'; Start-Sleep 1; [Shot]::Save($h,"$Out\after.png")
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
