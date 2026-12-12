<#
.SYNOPSIS
    The Device policy syncs visualisation (device-sync.xml) on its sample log,
    device-sync.evtx: in English and in the pseudo-locale.
.DESCRIPTION
    What each run checks is in lib\visual.ps1 (Test-Sample).
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\visual.ps1')

$sample = @{ Log = 'device-sync'; Tiles = 0; Bars = 1; Table = 2; Open = 1; Counted = $true }
Test-Sample $sample
Test-Sample $sample -Language qps-ploc
Complete-Test
