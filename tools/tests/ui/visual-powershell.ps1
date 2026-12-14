<#
.SYNOPSIS
    The PowerShell visualisation (powershell.xml) on its sample log, powershell.evtx: in English
    and in the pseudo-locale.
.DESCRIPTION
    What each run checks is in lib\visual.ps1 (Test-Sample).
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\visual.ps1')

$sample = @{ Log = 'powershell'; Tiles = 0; Bars = 1; Counts = $true; Table = 3; Open = $null; Counted = $false; Search = 'GetDelegateForFunctionPointer'; Found = 1 }
Test-Sample $sample
Test-Sample $sample -Language qps-ploc
Complete-Test
