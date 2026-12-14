<#
.SYNOPSIS
    The App crashes visualisation (app-crashes.xml) on its sample log, app-crashes.evtx: in
    English and in the pseudo-locale.
.DESCRIPTION
    What each run checks is in lib\visual.ps1 (Test-Sample).
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\visual.ps1')

$sample = @{ Log = 'app-crashes'; Tiles = 0; Bars = 1; Counts = $true; Table = 3; Open = 0; Counted = $false; Search = 'rundll32'; Found = 1 }
Test-Sample $sample
Test-Sample $sample -Language qps-ploc
Complete-Test
