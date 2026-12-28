<#
.SYNOPSIS
    The AI insights trial's mechanical pre-check: lists, for each answer, the numbers and the
    names in it that the model wasn't given.

.DESCRIPTION
    Reads an answers folder that BetterEventViewer.exe /ai-trial: wrote (each <item>.md has the
    answer and what the model was given) and writes check.md beside them:

    - every number in an answer (12, 0x9F, 14/12/2026, 1:20) that isn't in its input;
    - every name-like word in an answer (one with a capital inside or a digit, such as
      DRIVER_POWER_STATE_FAILURE, KB5034441 or svchost.exe) that isn't in its input.

    A word on the list isn't necessarily wrong (the model may know what a bug check's number
    is called); it is where a person reading the answers looks first. The trial's bar is no
    errors (docs\specs\ai-insights.md), and people judge every answer: this only points.

.EXAMPLE
    .\tools\ai-trial\check.ps1 .\tools\ai-trial\set-answers
#>
param(
    [Parameter(Mandatory)][string]$Answers
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 3.0

# The answer and what the model was given, from one of the trial's files.
function Read-Answer([string]$path) {
    $text = [IO.File]::ReadAllText($path) -replace "`r`n", "`n"
    $answer = if ($text -match '(?s)## Answer\n\n(.*?)\n\n## What the model was given') { $Matches[1] } else { '' }
    $given = if ($text -match '(?s)## What the model was given\n\n```text\n(.*)\n```') { $Matches[1] } else { '' }
    # (The app's instructions come first, then a blank line: only the page or event counts.)
    $given = ($given -split "`n`n", 2)[-1]
    [pscustomobject]@{ Answer = $answer; Given = $given }
}

# A number as it may be written in either: without thousands separators, lower case.
function Get-Plain([string]$s) { ($s -replace '(?<=\d),(?=\d{3})', '').ToLowerInvariant() }

# Whether the input has the word whole (so that 2 isn't found in 2026).
function Test-Given([string]$given, [string]$word) {
    [regex]::IsMatch($given, '(?<![0-9a-z_])' + [regex]::Escape((Get-Plain $word)) + '(?![0-9a-z_])')
}

$numberPattern = '0x[0-9a-fA-F]+|\d+(?:[.,:/-]\d+)*'
$namePattern = '\b(?=\w*[A-Z])(?=\w*[a-z0-9_])\w*(?:[a-z0-9_][A-Z]|[A-Z]{2,}_|\d)\w*\b|\b[\w-]+\.(?:exe|dll|sys|msi|ps1)\b|\b[A-Z][A-Z0-9]*_[A-Z0-9_]+\b'

$report = [Text.StringBuilder]::new()
[void]$report.AppendLine('# The trial''s pre-check')
[void]$report.AppendLine()
[void]$report.AppendLine('Numbers and names in each answer that are not in what the model was given (tools/ai-trial/check.ps1). People judge every answer; this only points.')
[void]$report.AppendLine()
$flagged = 0
$files = Get-ChildItem $Answers -Filter *.md | Where-Object Name -ne 'check.md' | Sort-Object Name
foreach ($file in $files) {
    $a = Read-Answer $file.FullName
    if (-not $a.Answer -or $a.Answer -eq '(none)') { continue }
    $given = Get-Plain $a.Given
    $numbers = @([regex]::Matches($a.Answer, $numberPattern) | ForEach-Object Value | Where-Object { -not (Test-Given $given $_) } | Select-Object -Unique)
    $names = @([regex]::Matches($a.Answer, $namePattern) | ForEach-Object Value | Where-Object { $_ -notmatch "^(?:$numberPattern)$" -and -not (Test-Given $given $_) } | Select-Object -Unique)
    if ($numbers.Count + $names.Count -eq 0) { continue }
    $flagged++
    [void]$report.AppendLine("## $($file.BaseName)")
    [void]$report.AppendLine()
    if ($numbers.Count) { [void]$report.AppendLine("- Numbers not given: $($numbers -join ', ')") }
    if ($names.Count) { [void]$report.AppendLine("- Names not given: $($names -join ', ')") }
    [void]$report.AppendLine()
}
[void]$report.AppendLine("$flagged of $($files.Count) answers have something to look at.")
$path = Join-Path $Answers 'check.md'
[IO.File]::WriteAllText($path, $report.ToString())
Write-Host "$flagged of $($files.Count) answers flagged: $path"
