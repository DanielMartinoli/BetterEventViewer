<#
.SYNOPSIS
    The Windows Update visualisation (windows-update.xml) on its sample log,
    windows-update.evtx: in English and in the pseudo-locale.
.DESCRIPTION
    What each run checks is in lib\visual.ps1 (Test-Sample).
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\visual.ps1')

$sample = @{ Log = 'windows-update'; Tiles = 0; Bars = 1; Counts = $true; Table = 2; Open = 0; Counted = $false }
Test-Sample $sample
Test-Sample $sample -Language qps-ploc
Complete-Test
