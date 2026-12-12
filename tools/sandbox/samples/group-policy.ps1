<#
.SYNOPSIS
    The sample of the Group Policy visualisation (group-policy.xml): group-policy.evtx. In Windows
    Sandbox only: sample-logs.ps1 runs it.
.DESCRIPTION
    Sets a local policy with one registry setting, so that applying policy has an extension to
    run, then applies policy by hand a few times: as it is, and once with a policy file that
    cannot be read (the extension fails).

    Windows applies policy itself at start-up and at sign-in. With -AfterStartUp (sample-logs.ps1
    passes it after each restart of the sandbox), this waits for those runs instead and saves the
    log again, now with them.
.PARAMETER Since
    Keep the events since then: when the sandbox first started (the log also holds events from
    when its image was made). By default, when it last started.
#>
param([string]$Out = 'C:\bev\out', [switch]$AfterStartUp, [string]$Since)
. (Join-Path $PSScriptRoot '..\sample-common.ps1')
if (-not $Since) { $Since = Started-At }
$log = 'Microsoft-Windows-GroupPolicy/Operational'

if ($AfterStartUp) {
    # 8000 ends the run at start-up, 8001 the one at sign-in, which comes after it.
    $boot = (Get-CimInstance Win32_OperatingSystem).LastBootUpTime
    for ($i = 0; $i -lt 18; $i++) {
        $logged = Get-WinEvent -FilterHashtable @{ LogName = $log; Id = 8001; StartTime = $boot } -ErrorAction SilentlyContinue
        if ($logged) { break }
        Start-Sleep -Seconds 10
    }
    Note "policy applied at start-up and sign-in: $([bool]$logged) after $($i * 10) s"
} else {
    function Set-SamplePolicy([switch]$Broken, [int]$Version) {
        $dir = "$env:WINDIR\System32\GroupPolicy"
        New-Item -ItemType Directory -Force "$dir\Machine" | Out-Null
        if ($Broken) {
            [IO.File]::WriteAllBytes("$dir\Machine\Registry.pol", [byte[]](1..64))
        } else {
            # A registry policy file: "PReg", version 1, then [key;value;type;size;data] in UTF-16.
            $u = [Text.Encoding]::Unicode
            $b = New-Object System.Collections.Generic.List[byte]
            $b.AddRange([byte[]](0x50, 0x52, 0x65, 0x67, 1, 0, 0, 0))
            $b.AddRange($u.GetBytes('[')); $b.AddRange($u.GetBytes("Software\Policies\Sample`0")); $b.AddRange($u.GetBytes(';'))
            $b.AddRange($u.GetBytes("Setting`0")); $b.AddRange($u.GetBytes(';'))
            $b.AddRange([BitConverter]::GetBytes([int]4)); $b.AddRange($u.GetBytes(';'))    # REG_DWORD
            $b.AddRange([BitConverter]::GetBytes([int]4)); $b.AddRange($u.GetBytes(';'))    # its size
            $b.AddRange([BitConverter]::GetBytes([int]$Version)); $b.AddRange($u.GetBytes(']'))
            [IO.File]::WriteAllBytes("$dir\Machine\Registry.pol", $b.ToArray())
        }
        # The registry extension and the tool that wrote the policy, and a version that has changed.
        Set-Content "$dir\gpt.ini" "[General]`r`ngPCMachineExtensionNames=[{35378EAC-683F-11D2-A89A-00C04FBBCFA2}{D02B1F72-3407-48AE-BA88-E8213C6761F1}]`r`nVersion=$Version" -Encoding ASCII
    }
    Set-SamplePolicy -Version 1
    gpupdate /force | Out-Null; Note "gpupdate (policy set): $LASTEXITCODE"
    Start-Sleep -Seconds 3
    Set-SamplePolicy -Broken -Version 2
    gpupdate /target:computer /force | Out-Null; Note "gpupdate (policy file broken): $LASTEXITCODE"
    Start-Sleep -Seconds 3
    Set-SamplePolicy -Version 3
    gpupdate /target:computer /force | Out-Null; Note "gpupdate (policy mended): $LASTEXITCODE"
    Start-Sleep -Seconds 3
}

wevtutil epl $log "$Out\group-policy.evtx" /ow:true "/q:*[System[TimeCreated[@SystemTime>='$Since']]]"
Note "group-policy.evtx: $(Count-Events "$Out\group-policy.evtx") events"
