<#
.SYNOPSIS
    The Wi-Fi connections visualisation (wlan.xml) on its sample log, wlan.evtx: in English and
    in the pseudo-locale.
.DESCRIPTION
    What each run checks is in lib\visual.ps1 (Test-Sample).
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\visual.ps1')

$sample = @{ Log = 'wlan'; Tiles = 0; Bars = 1; Table = 2; Open = 0; Counted = $true; Search = 'Example Guest'; Found = 1 }
Test-Sample $sample
Test-Sample $sample -Language qps-ploc
Complete-Test
