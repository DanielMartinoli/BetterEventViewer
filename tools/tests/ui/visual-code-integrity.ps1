<#
.SYNOPSIS
    The Code Integrity blocks visualisation (code-integrity.xml) on its sample log,
    code-integrity.evtx: in English and in the pseudo-locale. Also in a narrow window, where
    its tab is in the More tabs menu.
.DESCRIPTION
    What each run checks is in lib\visual.ps1 (Test-Sample).
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\visual.ps1')

$sample = @{ Log = 'code-integrity'; Tiles = 0; Bars = 1; Counts = $true; Table = 2; Open = 0; Counted = $true; Crowded = $true }
Test-Sample $sample
Test-Sample $sample -Language qps-ploc
# Its name and tabs are too wide together for a narrow window's row: the More tabs menu.
Test-Sample $sample -Settings VisualNarrow
Complete-Test
