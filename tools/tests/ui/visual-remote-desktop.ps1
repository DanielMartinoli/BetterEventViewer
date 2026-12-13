<#
.SYNOPSIS
    The Remote Desktop visualisation (remote-desktop.xml) on its sample log,
    remote-desktop.evtx: in English and in the pseudo-locale.
.DESCRIPTION
    What each run checks is in lib\visual.ps1 (Test-Sample).
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\visual.ps1')

$sample = @{ Log = 'remote-desktop'; Tiles = 0; Bars = 1; Table = 3; Open = 0; Counted = $true; Search = 'jordan'; Found = 1 }
Test-Sample $sample
Test-Sample $sample -Language qps-ploc
Complete-Test
