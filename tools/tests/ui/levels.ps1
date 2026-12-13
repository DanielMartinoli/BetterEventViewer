<#
.SYNOPSIS
    The level chips: one for each level the log has, named with its count; pressing one shows
    only that level, Ctrl adds or takes away a level, pressing the only one on shows every level
    again; with the search box, both apply.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\events.ps1')

$events = Read-Sample 'tasks'
$total = $events.Count
$count = @{}
foreach ($l in 1..5) { $count[$l] = @($events | Where-Object { $_.Level -eq $l -or ($l -eq 4 -and $_.Level -eq 0) }).Count }
$names = @{ 1 = 'Critical'; 2 = 'Error'; 3 = 'Warning'; 4 = 'Information'; 5 = 'Verbose' }
function Chip([int]$Level) { Element "Chip$Level" }
function Levels-Shown { @(Rows | ForEach-Object { Row-Level $_ } | Sort-Object -Unique) -join ', ' }

Invoke-Run 'the level chips' {
    Start-Log 'tasks'
    foreach ($l in 1..5) {
        $chip = Chip $l
        $want = if ($count[$l] -eq 1) { "$($names[$l]): 1 event" } else { "$($names[$l]): $($count[$l]) events" }
        if ($count[$l] -eq 0) { Check (-not $chip) "the log has no $($names[$l]) events, and no chip for them" }
        else { Check ($chip -and $chip.Current.Name -eq $want -and -not (Test-On $chip)) "the $($names[$l]) chip says how many ('$($chip.Current.Name)'), and is off" }
    }

    Toggle (Chip 2)
    Check ((Wait-Shown $count[2] 5) -and (Test-On (Chip 2)) -and (Levels-Shown) -eq 'Error') "pressing Error shows only errors ($((Counts).Text): $(Levels-Shown))"
    Toggle (Chip 3)
    Check ((Wait-Shown $count[3] 5) -and (Test-On (Chip 3)) -and -not (Test-On (Chip 2))) "pressing Warning instead shows only warnings ($((Counts).Text))"
    With-Keys $CtrlKeys { (Chip 2).GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle() }
    Check ((Wait-Shown ($count[2] + $count[3]) 5) -and (Test-On (Chip 2)) -and (Test-On (Chip 3))) "Ctrl adds Error to them ($((Counts).Text): $(Levels-Shown))"
    Shot 'errors and warnings'
    With-Keys $CtrlKeys { (Chip 3).GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle() }
    Check ((Wait-Shown $count[2] 5) -and -not (Test-On (Chip 3))) "Ctrl again takes Warning away ($((Counts).Text))"
    Toggle (Chip 2)
    Check ((Wait-Shown $total 5) -and -not (Test-On (Chip 2))) "pressing the only chip on shows every level again ($((Counts).Text))"

    Toggle (Chip 4)
    $both = @($events | Where-Object { $_.Id -eq 110 -and $_.Level -in 0, 4 }).Count
    Search 'id:110'
    Check (Wait-Shown $both 5) "with the search box, both apply: information events with ID 110 ($((Counts).Text))"
    Search ''
    Toggle (Chip 4)
    Check (Wait-Shown $total 5) "turning both off shows everything ($((Counts).Text))"
}

Complete-Test
