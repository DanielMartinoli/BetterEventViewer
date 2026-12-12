<#
.SYNOPSIS
    The Group Policy visualisation (group-policy.xml) on its sample log, group-policy.evtx: in
    English and in the pseudo-locale.
.DESCRIPTION
    What each run checks is in lib\visual.ps1 (Test-Sample).
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\visual.ps1')

$sample = @{ Log = 'group-policy'; Tiles = 0; Bars = 1; Table = 2; Open = $null; Counted = $true }
Test-Sample $sample
Test-Sample $sample -Language qps-ploc
Complete-Test
