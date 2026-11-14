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

.EXAMPLE
    .\tools\winmd-interface.ps1 IAutomationPropertiesStatics, IAutomationPeer
#>
param(
    [Parameter(Mandatory)][string[]]$Names,
    [string]$Winmd
)

$ErrorActionPreference = 'Stop'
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
            "   [$slot] $($md.GetString($md.GetMethodDefinition($mh).Name))"
            $slot++
        }
    }
} finally {
    $stream.Dispose()
}
