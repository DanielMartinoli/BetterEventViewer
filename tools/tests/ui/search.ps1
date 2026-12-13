<#
.SYNOPSIS
    The search box narrows the event list as it is typed in: event IDs (one, a range, a list,
    excluded), level:, source:, task:, message: with a phrase, time: for a second and a range, and terms
    together; the list's count says how many it shows. A search nothing matches says so in the
    list; Esc clears it, and a second Esc goes back to the list.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\events.ps1')

$events = Read-Sample 'tasks'
$total = $events.Count
# Seconds of local time (the sample was made in a minute): the newest event's, and a range from
# the oldest event's to the middle one's.
function Second([datetime]$T) { $T.Date.AddHours($T.Hour).AddMinutes($T.Minute).AddSeconds($T.Second) }
$byTime = @($events | Sort-Object Time)
$second = Second $byTime[-1].Time
$from = Second $byTime[0].Time
$to = Second $byTime[[int]($byTime.Count / 2)].Time
$format = 'yyyy-MM-ddTHH:mm:ss'
$task = ($events | Group-Object Task | Sort-Object Count -Descending | Select-Object -First 1).Name
$phrase = 'Build index'
$cases = @(
    @{ Text = 'id:110'; What = 'one event ID'; Where = { $_.Id -eq 110 } }
    @{ Text = 'id:100-110'; What = 'a range of IDs'; Where = { $_.Id -ge 100 -and $_.Id -le 110 } }
    @{ Text = 'id:100,201'; What = 'a list of IDs'; Where = { $_.Id -in 100, 201 } }
    @{ Text = '-id:110'; What = 'an ID left out'; Where = { $_.Id -ne 110 } }
    @{ Text = 'level:error'; What = 'a level'; Where = { $_.Level -eq 2 } }
    @{ Text = 'source:TaskScheduler'; What = 'part of the source'; Where = { $_.Source -like '*TaskScheduler*' } }
    @{ Text = "task:`"$task`""; What = 'a task category'; Where = { $_.Task -eq $task } }
    @{ Text = "message:`"$phrase`""; What = 'a phrase in the message'; Where = { $_.Message -like "*$phrase*" } }
    @{ Text = "time:$($second.ToString($format))"; What = 'a second'; Where = { $_.Time -ge $second -and $_.Time -lt $second.AddSeconds(1) } }
    @{ Text = "time:$($from.ToString($format))..$($to.ToString($format))"; What = 'a range of time'
        Where = { $_.Time -ge $from -and $_.Time -lt $to.AddSeconds(1) } }
    @{ Text = "`"$phrase`" -level:information"; What = 'terms together'; Where = { $_.Message -like "*$phrase*" -and $_.Level -notin 0, 4 } }
)

Invoke-Run 'the search box' {
    Start-Log 'tasks'
    foreach ($c in $cases) {
        $expected = @($events | Where-Object $c.Where).Count
        Search $c.Text
        $ok = Wait-Shown $expected 5
        # (The list makes rows only for those in view and a few beyond: a small window has
        # fewer than 40.)
        $ids = @(Row-Ids)
        $rows = if ($expected -le 20) { $ids.Count -eq $expected } else { $ids.Count -ge 20 }
        Check ($ok -and $rows) "$($c.What), '$($c.Text)': $expected of $total events ('$((Counts).Text)', $($ids.Count) rows)"
    }
    Search ''
    Check (Wait-Shown $total 5) "an empty box shows every event again ('$((Counts).Text)')"
}

Invoke-Run 'a search nothing matches' {
    Start-Log 'tasks'
    (Element 'SearchBox').SetFocus(); Start-Sleep -Milliseconds 300
    Search 'nothing.matches.this'
    $message = Name 'ContentMessage'
    Check ((Wait-Shown 0 5) -and @(Rows).Count -eq 0) "the list is empty ('$((Counts).Text)')"
    Check ($message -like '*nothing.matches.this*') "and says that nothing matches ('$message')"
    Check (-not (Element 'FEventId')) 'the preview pane shows no event'
    Shot 'nothing matches'
    Check ((Focused).Current.AutomationId -eq 'SearchBox') "the focus is in the search box ($(Focus-Text))"
    Key 0x1B   # Esc
    Check ((Get-UiValue -Id SearchBox) -eq '' -and (Wait-Shown $total 5)) "Esc clears the search ('$((Counts).Text)')"
    Key 0x1B
    Check (Test-FocusInList) "a second Esc goes back to the list ($(Focus-Text))"
}

Invoke-Run 'in the pseudo-locale' {
    Start-Log 'tasks' '/lang:qps-ploc'
    $expected = @($events | Where-Object { $_.Id -eq 110 }).Count
    Search 'id:110'
    Check (Wait-Shown $expected 5) "the field names are the same in every language: 'id:110' finds $expected ('$((Counts).Text)')"
}

Complete-Test
