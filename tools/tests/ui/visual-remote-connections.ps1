<#
.SYNOPSIS
    The Remote Desktop connections visualisation (remote-connections.xml) on its sample log,
    remote-connections.evtx: in English and in the pseudo-locale.
.DESCRIPTION
    What each run checks is in lib\visual.ps1 (Test-Sample).
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\visual.ps1')

$sample = @{ Log = 'remote-connections'; Tiles = 0; Bars = 1; Counts = $true; Table = 3; Open = 0; Counted = $false; Search = 'jordan'; Found = 1 }
Test-Sample $sample
Test-Sample $sample -Language qps-ploc
Complete-Test
