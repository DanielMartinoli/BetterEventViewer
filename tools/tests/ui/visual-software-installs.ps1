<#
.SYNOPSIS
    The Software installs visualisation (software-installs.xml) on its sample log,
    software-installs.evtx: in English and in the pseudo-locale.
.DESCRIPTION
    What each run checks is in lib\visual.ps1 (Test-Sample).
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\visual.ps1')

$sample = @{ Log = 'software-installs'; Tab = 2; Tiles = 0; Bars = 1; Counts = $true; Table = 3; Open = 0; Counted = $false; Search = 'Sample Reader'; Found = 1 }
Test-Sample $sample
Test-Sample $sample -Language qps-ploc
Complete-Test
