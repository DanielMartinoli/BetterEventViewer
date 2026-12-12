<#
.SYNOPSIS
    The Start-up and shutdown visualisation (boot.xml) on its sample log, boot.evtx: in English
    and in the pseudo-locale.
.DESCRIPTION
    What each run checks is in lib\visual.ps1 (Test-Sample).
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\visual.ps1')

$sample = @{ Log = 'boot'; Tiles = 0; Bars = 1; Table = 4; Open = $null; Counted = $true }
Test-Sample $sample
Test-Sample $sample -Language qps-ploc
Complete-Test
