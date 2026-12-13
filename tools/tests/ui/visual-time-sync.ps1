<#
.SYNOPSIS
    The Time sync visualisation (time-sync.xml) on its sample log, time-sync.evtx: in English
    and in the pseudo-locale.
.DESCRIPTION
    What each run checks is in lib\visual.ps1 (Test-Sample).
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\visual.ps1')

$sample = @{ Log = 'time-sync'; Tab = 4; Tiles = 0; Bars = 1; Counts = $true; Table = 3; Open = 0; Counted = $true; Search = 'ntp2.sample.test'; Found = 1 }
Test-Sample $sample
Test-Sample $sample -Language qps-ploc
Complete-Test
