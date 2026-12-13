<#
.SYNOPSIS
    The Device management visualisation (device-management.xml) on its sample log,
    device-management.evtx: in English and in the pseudo-locale.
.DESCRIPTION
    What each run checks is in lib\visual.ps1 (Test-Sample). The log has a second tab, Device
    policy syncs (device-sync.xml): this one is first.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\visual.ps1')

$sample = @{ Log = 'device-management'; Tiles = 0; Bars = 1; Counts = $true; Table = 3; Open = 0; Counted = $true; Search = 'ConfigureTimeZone'; Found = 1 }
Test-Sample $sample
Test-Sample $sample -Language qps-ploc
Complete-Test
