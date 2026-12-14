<#
.SYNOPSIS
    The Sign-ins and accounts visualisation (sign-ins.xml) on its sample log, sign-ins.evtx: in
    English and in the pseudo-locale.
.DESCRIPTION
    What each run checks is in lib\visual.ps1 (Test-Sample).
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\visual.ps1')

$sample = @{ Log = 'sign-ins'; Tab = 2; Tiles = 0; Bars = 2; Counts = $true; Table = 3; Open = 0; Counted = $false }
Test-Sample $sample
Test-Sample $sample -Language qps-ploc
Complete-Test
