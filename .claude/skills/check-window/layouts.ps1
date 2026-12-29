# Opens a project with a layout, saves it from the menu "File" as the same file, and prints the layout's page with `geotiffy print`.
# The window has no designer yet, so what is checked is that the layout comes back with the project and is saved as it was.
# Run from the repository root, with -File the site.geotiffy of make_layout.py.
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$File)
$File=(Resolve-Path $File).Path
$before=(Get-Content $File -Raw | ConvertFrom-Json).layouts | ConvertTo-Json -Depth 20 -Compress
$written=(Get-Item $File).LastWriteTimeUtc
. (Join-Path $PSScriptRoot 'drive-window.ps1')
try {
  Start-Sleep -Seconds 3; [Shot]::Save($h,"$Out\layouts-opened.png")
  Press 'File'; Press 'Save project'; Start-Sleep -Seconds 2; [Shot]::Save($h,"$Out\layouts-saved.png")
} catch { $failed=$true; "FAILED: $_"; [Shot]::Save($h,"$Out\failed.png") } finally { Stop-It }
$after=(Get-Content $File -Raw | ConvertFrom-Json).layouts | ConvertTo-Json -Depth 20 -Compress
"saved again: $((Get-Item $File).LastWriteTimeUtc -gt $written)"
"layouts kept: $($after -ne $null -and $after -eq $before)"
& (Join-Path $PWD 'target\release\geotiffy.exe') print $File "$Out\layouts-page.png" --dpi 100 --overwrite
"print exit code: $LASTEXITCODE"
