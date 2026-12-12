<#
.SYNOPSIS
    The Scheduled tasks visualisation (tasks.xml) on its sample log, tasks.evtx: in English and
    in the pseudo-locale.
.DESCRIPTION
    What each run checks is in lib\visual.ps1 (Test-Sample).
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\visual.ps1')

$sample = @{ Log = 'tasks'; Tiles = 0; Table = 1; Open = 0; Counted = $true; Search = 'id:101'; Found = 1 }
Test-Sample $sample
Test-Sample $sample -Language qps-ploc
Complete-Test
