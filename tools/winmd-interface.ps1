<#
.SYNOPSIS
    Prints a WinRT interface's IID and its methods with their vtable slots, from
    Microsoft.UI.Xaml.winmd.

.DESCRIPTION
    The winio-winui3 projection is a subset: some WinUI interfaces are not in it. Those the
    app needs anyway are called through their vtables (ui/src/a11y.rs), which takes the
    interface's IID and each method's slot. This prints both, so they come from the metadata
    rather than from memory. Slots 0-5 are IUnknown and IInspectable; the interface's own
    methods follow in the order the metadata lists them.

    The winmd is in the Microsoft.WindowsAppSDK.WinUI NuGet package
    (%USERPROFILE%\.nuget\packages\microsoft.windowsappsdk.winui\<version>\metadata).
    Needs PowerShell 7 (System.Reflection.Metadata).

    The language model of AI insights (ui/src/ai.rs) is in the Microsoft.WindowsAppSDK.AI
    package's metadata: pass that winmd with -Winmd. Its test runs this with -Parameters.

.EXAMPLE
    .\tools\winmd-interface.ps1 IAutomationPropertiesStatics, IAutomationPeer

.EXAMPLE
    .\tools\winmd-interface.ps1 ILanguageModel2 -Parameters -Winmd "$env:USERPROFILE\.nuget\packages\microsoft.windowsappsdk.ai\2.7.2\metadata\Microsoft.Windows.AI.Text.winmd"
#>
param(
    [Parameter(Mandatory)][string[]]$Names,
    [string]$Winmd,
    # Lists each method's parameters too, which tells overloads apart.
    [switch]$Parameters
)

$ErrorActionPreference = 'Stop'
# (pwsh -File passes a list as one string.)
$Names = $Names -split ','
if (-not $Winmd) {
    $root = Join-Path $env:USERPROFILE '.nuget\packages\microsoft.windowsappsdk.winui'
    $Winmd = Get-ChildItem $root -Directory | Sort-Object { [version]($_.Name -replace '[^0-9.].*$', '') } -Descending |
        ForEach-Object { Join-Path $_.FullName 'metadata\Microsoft.UI.Xaml.winmd' } | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $Winmd) { throw "Microsoft.UI.Xaml.winmd not found under $root. Pass -Winmd." }
}

$stream = [System.IO.File]::OpenRead($Winmd)
try {
    $pe = [System.Reflection.PortableExecutable.PEReader]::new($stream)
    $md = [System.Reflection.Metadata.PEReaderExtensions]::GetMetadataReader($pe)
    foreach ($handle in $md.TypeDefinitions) {
        $type = $md.GetTypeDefinition($handle)
        $name = $md.GetString($type.Name)
        if ($Names -notcontains $name) { continue }
        $guid = ''
        foreach ($ah in $type.GetCustomAttributes()) {
            $attribute = $md.GetCustomAttribute($ah)
            if ($attribute.Constructor.Kind -ne 'MemberReference') { continue }
            $ctor = $md.GetMemberReference([System.Reflection.Metadata.MemberReferenceHandle]$attribute.Constructor)
            $owner = $md.GetTypeReference([System.Reflection.Metadata.TypeReferenceHandle]$ctor.Parent)
            if ($md.GetString($owner.Name) -eq 'GuidAttribute') {
                $bytes = $md.GetBlobBytes($attribute.Value)
                $guid = [Guid]::new([byte[]]$bytes[2..17]).ToString()
            }
        }
        "$($md.GetString($type.Namespace)).$name  $guid"
        $slot = 6
        foreach ($mh in $type.GetMethods()) {
            $method = $md.GetMethodDefinition($mh)
            $line = "   [$slot] $($md.GetString($method.Name))"
            if ($Parameters) {
                # (The return value is a parameter without a name.)
                $named = @($method.GetParameters() | ForEach-Object { $md.GetString($md.GetParameter($_).Name) } | Where-Object { $_ })
                $named = @($named | Where-Object { $_ -notin 'result', 'operation' })
                $line += "($($named -join ', '))"
            }
            $line
            $slot++
        }
    }
} finally {
    $stream.Dispose()
}
