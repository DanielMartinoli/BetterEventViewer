<#
.SYNOPSIS
    The Restarts visualisation (restarts.xml) on its sample log, restarts.evtx: in English and
    in the pseudo-locale.
.DESCRIPTION
    What each run checks is in lib\visual.ps1 (Test-Sample).
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\visual.ps1')

$sample = @{ Log = 'restarts'; Tab = 2; Tiles = 0; Bars = 1; Table = 3; Open = 1; Counted = $true }
Test-Sample $sample
Test-Sample $sample -Language qps-ploc
Complete-Test
