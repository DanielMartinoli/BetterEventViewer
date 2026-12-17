<#
.SYNOPSIS
    What the showcase scripts share: the sandbox's clock. Windows stamps an event with the time
    it is written, so a script sets the clock to each event's time, oldest first, and puts it
    back at the end. In Windows Sandbox only.
.DESCRIPTION
    - Start-Clock: remembers what the time really is, and stops the services that would correct it.
    - At: sets the clock to a time of day so many days ago (and a few seconds).
    - Forward: moves the clock on some seconds.
    - Restore-Clock: puts the clock back, and says how often it was not where it was set.
#>
if ($env:USERNAME -ne 'WDAGUtilityAccount') { throw 'This sets the clock and writes events: run it in Windows Sandbox only.' }

function Start-Clock([int]$Seed) {
    $script:Random = New-Object Random $Seed   # the same history every time
    $script:Started = Get-Date
    $script:Watch = [Diagnostics.Stopwatch]::StartNew()
    $script:Today = $script:Started.Date
    $script:Slipped = 0
    foreach ($s in 'w32time', 'vmictimesync') { Stop-Service $s -Force -ErrorAction SilentlyContinue }
}
function Pick([int]$from, [int]$to) { $script:Random.Next($from, $to) }
function At([int]$daysAgo, [int]$hour, [int]$minute) {
    $when = $script:Today.AddDays(-$daysAgo).AddHours($hour).AddMinutes($minute).AddSeconds((Pick 0 50))
    # (Never ahead of the real time: an event from the future would stay on top of the log.)
    if ($when -gt $script:Started) { $when = $script:Started.AddMinutes(-(Pick 5 40)) }
    Set-Date $when | Out-Null
    if ([Math]::Abs(((Get-Date) - $when).TotalSeconds) -gt 5) { $script:Slipped++ }
}
function Forward([int]$seconds) { Set-Date (Get-Date).AddSeconds($seconds) | Out-Null }
function Restore-Clock {
    Set-Date ($script:Started + $script:Watch.Elapsed) | Out-Null
    foreach ($s in 'vmictimesync', 'w32time') { Start-Service $s -ErrorAction SilentlyContinue }
    Note "showcase: the clock was not where it was set $script:Slipped times"
}