<#
.SYNOPSIS
    The sample of the Microsoft Entra visualisation (entra.xml): entra.evtx. In Windows Sandbox
    only: sample-logs.ps1 runs it.
.DESCRIPTION
    Signing in to Microsoft Entra ID needs a joined PC, which a sandbox isn't, so the events are
    written under the provider's own identity (Write-Event), as a joined PC logs them: an app
    that needs multi-factor authentication (three times), a sign-in token revoked and one that
    expired, a refused sign-in, a network error, and an expired password. Every name, ID and
    address is made up, or Microsoft's public sign-in address.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$since = (Get-Date).ToUniversalTime().AddSeconds(-2).ToString('yyyy-MM-ddTHH:mm:ss.000Z')
$aad = Open-Provider 'Microsoft-Windows-AAD'
$n = 0
function Ids { $script:n++; "Trace ID: 00000000-0000-4000-8000-0000000001$('{0:D2}' -f $n) Correlation ID: 00000000-0000-4000-8000-0000000002$('{0:D2}' -f $n) Timestamp: $((Get-Date).ToUniversalTime().ToString('yyyy-MM-dd HH:mm:ss'))Z" }
$token = 'https://login.microsoftonline.com/organizations/oauth2/v2.0/token'
$mfa = 'AADSTS50076: Due to a configuration change made by your administrator, or because you moved to a new location, you must use multi-factor authentication to access ''00000000-0000-0000-0000-00000000a001''.'

foreach ($i in 1..3) {
    Write-Event $aad 1098 @{ Error = 0xCAA2000C; ErrorMessage = 'The request requires user interaction.'
        AdditionalInformation = "Code: interaction_required Description: $mfa $(Ids)" }
    Pause 300
}
Write-Event $aad 1250 @{ Result = 0xCAA2000C; UserIdentity = 'avery@sample.test'; CredentialType = 1; CorrelationID = '00000000-0000-4000-8000-000000000301'
    EndpointUri = $token; Method = 'POST'; HTTPTransportError = 0; HTTPStatus = 400; ErrorCode = 'interaction_required'; ErrorDescription = "$mfa $(Ids)" }
Pause 300
Write-Event $aad 1097 @{ Error = 0xCAA20003; ErrorMessage = 'Authorization grant failed for this user.'
    AdditionalInformation = "Code: invalid_grant Description: AADSTS50173: The provided grant has expired due to it being revoked, a fresh auth token is needed. The user might have changed or reset their password. $(Ids)" }
Pause 300
Write-Event $aad 1081 @{ Error = 'invalid_grant'; ErrorDescription = "AADSTS700082: The refresh token has expired due to inactivity. $(Ids)"; CorrelationID = '00000000-0000-4000-8000-000000000302' }
Pause 300
Write-Event $aad 1094 @{ Status = 0xC000006D; CorrelationID = '00000000-0000-4000-8000-000000000303' }
Pause 300
Write-Event $aad 1085 @{ Status = 0xC000006D; CorrelationID = '00000000-0000-4000-8000-000000000304' }
Pause 300
Write-Event $aad 1025 @{ value = 503; Method = 'POST'; EndpointUri = $token; CorrelationID = '00000000-0000-4000-8000-000000000305' }
Pause 300
Write-Event $aad 1104 @{ API = 'AadCloudAPPlugin::GenericCallPkg'; Result = 0xC000023C }
Pause 300
Write-Event $aad 1210 @{ value = 'https://portal.microsoftonline.com/ChangePassword.aspx' }

Start-Sleep -Seconds 3
$file = "$Out\entra.evtx"
wevtutil epl Microsoft-Windows-AAD/Operational $file "/q:*[System[TimeCreated[@SystemTime>='$since']]]" /ow:true
Note "entra.evtx: $LASTEXITCODE, $(Count-Events $file) events"
