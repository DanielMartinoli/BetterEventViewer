<#
.SYNOPSIS
    The Firewall visualisation (firewall.xml) on its sample log, firewall.evtx: in English and
    in the pseudo-locale.
.DESCRIPTION
    What each run checks is in lib\visual.ps1 (Test-Sample).
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\visual.ps1')

$sample = @{ Log = 'firewall'; Tiles = 0; Bars = 1; Counts = $true; Table = 3; Open = 0; Counted = $true; Search = 'Sample Updater'; Found = 1 }
Test-Sample $sample
Test-Sample $sample -Language qps-ploc
Complete-Test
