<#
.SYNOPSIS
    The Services visualisation (services.xml) on its sample log, services.evtx: in English and
    in the pseudo-locale.
.DESCRIPTION
    What each run checks is in lib\visual.ps1 (Test-Sample).
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\visual.ps1')

$sample = @{ Log = 'services'; Tab = 3; Tiles = 0; Bars = 1; Counts = $true; Table = 3; Open = 0; Counted = $false; Search = 'Sample Slow'; Found = 1 }
Test-Sample $sample
Test-Sample $sample -Language qps-ploc
Complete-Test
