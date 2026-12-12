<#
.SYNOPSIS
    The DNS lookups visualisation (dns.xml) on its sample log, dns.evtx: in English and in the
    pseudo-locale. Also in the light theme, a narrow window and right to left (one
    visualisation is enough for those).
.DESCRIPTION
    What each run checks is in lib\visual.ps1 (Test-Sample).
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\visual.ps1')

$sample = @{ Log = 'dns'; Tiles = 0; Bars = 1; Counts = $true; Table = 2; Open = 0; Counted = $true; Search = 'name.invalid'; Found = 1 }
Test-Sample $sample
Test-Sample $sample -Language qps-ploc
Test-Sample $sample -Settings VisualLight
Test-Sample $sample -Settings VisualNarrow
Test-Sample $sample -Language qps-plocm
Complete-Test
