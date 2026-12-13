<#
.SYNOPSIS
    The Windows LAPS visualisation (laps.xml) on its sample log, laps.evtx: in English and in
    the pseudo-locale.
.DESCRIPTION
    What each run checks is in lib\visual.ps1 (Test-Sample).
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\visual.ps1')

$sample = @{ Log = 'laps'; Tiles = 0; Bars = 1; Counts = $true; Table = 3; Open = 0; Counted = $true }
Test-Sample $sample
Test-Sample $sample -Language qps-ploc
Complete-Test
