<#
.SYNOPSIS
    The Security changes visualisation (security-changes.xml) on its sample log,
    security-changes.evtx: in English and in the pseudo-locale.
.DESCRIPTION
    What each run checks is in lib\visual.ps1 (Test-Sample).
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\visual.ps1')

$sample = @{ Log = 'security-changes'; Tiles = 0; Bars = 1; Counts = $true; Table = 3; Open = $null; Counted = $true; Search = 'SeBackupPrivilege'; Found = 2 }
Test-Sample $sample
Test-Sample $sample -Language qps-ploc
Complete-Test
