<#
.SYNOPSIS
    The Wired network sign-ins visualisation (wired.xml) on its sample log, wired.evtx: in
    English and in the pseudo-locale.
.DESCRIPTION
    What each run checks is in lib\visual.ps1 (Test-Sample).
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\visual.ps1')

$sample = @{ Log = 'wired'; Tiles = 0; Bars = 1; Counts = $true; Table = 2; Open = 0; Counted = $true }
Test-Sample $sample
Test-Sample $sample -Language qps-ploc
Complete-Test
