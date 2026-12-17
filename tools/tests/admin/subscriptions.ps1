<#
.SYNOPSIS
    Subscriptions: setting up the Windows Event Collector service, then creating, disabling and
    deleting a source-initiated subscription, checked with wecutil.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\admin.ps1')
. (Join-Path $PSScriptRoot '..\lib\audit.ps1')

# What wecutil says about the test's subscription, and its exit code in $LASTEXITCODE.
function Get-Subscription { & { $ErrorActionPreference = 'Continue'; (wecutil gs BevTest 2>&1) -join "`n" } }

Invoke-Run 'subscriptions' {
    cmd /c 'wecutil ds BevTest >nul 2>nul'
    Start-App '/c:System' 'Admin'
    Select-UiItem -Under Tree -NameStartsWith 'Subscriptions' | Out-Null
    Start-Sleep 2
    if ((Get-Service Wecsvc).Status -ne 'Running') {
        Invoke-UiElement -Id SetUp; Start-Sleep 2; Close-AppDialog -Button Primary; Start-Sleep 10
        $s = Get-Service Wecsvc
        Check ($s.Status -eq 'Running') "Set up starts the Windows Event Collector service ($($s.Status), $($s.StartType))"
    }
    Shot 'subscriptions page'
    Check-Surface 'the Subscriptions page' (Root)
    Invoke-UiElement -Id Create; Start-Sleep 2
    Check-Surface 'the Create Subscription form' (Root)
    Set-UiValue -Id Name -Value 'BevTest'
    Set-UiValue -Id Description -Value 'Sandbox test'
    Select-Id 'Source'
    Invoke-UiElement -Id SelectEvents; Start-Sleep 2
    Set-UiValue -Id Logs -Value 'Application'
    Set-UiValue -Id Ids -Value '101'
    Shot 'subscription filter'
    Check-Surface 'the subscription''s Select Events dialog' (Dialog)
    Close-AppDialog -Button Primary; Start-Sleep 2
    Shot 'subscription dialog'
    Close-AppDialog -Button Primary; Start-Sleep 4
    Shot 'subscription created'
    # Off a domain, the default security descriptor (Domain Computers) cannot be used, so
    # Windows saves the subscription but cannot start it: the app says so and closes the form.
    $tree = Get-UiTree -Depth 40 -MaxItems 4000 | Out-String -Width 400
    if ($tree -match 'Subscription saved but not started') {
        Write-Host '  (told it was saved but not started, as off a domain)'
        Close-AppDialog; Start-Sleep 2
    }
    Check (-not (Element 'Sddl')) 'the Create subscription form closes'
    Check ([bool](Name 'Create')) 'the Create button has a name for screen readers'
    $gs = Get-Subscription
    Check ($LASTEXITCODE -eq 0 -and $gs -match 'SubscriptionType: SourceInitiated' -and $gs -match 'Enabled: true' -and $gs -match 'EventID=101') 'the subscription is created: source initiated, enabled, Application event 101' $gs
    Invoke-UiMenuItem -Id More0 -NameStartsWith 'Disable' | Out-Null; Start-Sleep 1
    $gs = Get-Subscription
    Check ($gs -match 'Enabled: false') 'its menu disables it' $gs
    Invoke-UiMenuItem -Id More0 -NameStartsWith 'Delete' -WaitMilliseconds 1000 | Out-Null
    Close-AppDialog -Button Primary; Start-Sleep 2
    Shot 'subscription deleted'
    Check ((wecutil es) -notcontains 'BevTest') 'and deletes it'
}
Complete-Test
