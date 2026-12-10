# The toolchain for the scripts that build (build.ps1, package.ps1, vs-cargo.ps1) and the
# sandbox test: dot-source it. Add-CargoToPath puts rustup's cargo on PATH; Get-HostArch is
# this PC's architecture; Assert-Msvc checks that Visual Studio's C++ build tools are installed
# for the MSVC Rust toolchain, with a clear message when they aren't. Rust finds the linker
# itself (through the Visual Studio installer's records), and ui/build.rs finds the Windows
# SDK's rc.exe.

function Add-CargoToPath { $env:PATH = (Join-Path $env:USERPROFILE '.cargo\bin') + ';' + $env:PATH }

# arm64 or x64: this PC's, not this process's. On an Arm PC, a PowerShell started from an x64
# program (Git Bash, an x64 terminal or editor) runs as x64 and its PROCESSOR_ARCHITECTURE is
# AMD64; the machine's own value is in the registry's system environment.
function Get-HostArch {
    $arch = [Microsoft.Win32.Registry]::GetValue(
        'HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Control\Session Manager\Environment',
        'PROCESSOR_ARCHITECTURE', $null)
    if (-not $arch) { $arch = $env:PROCESSOR_ARCHITECTURE }
    if ($arch -eq 'ARM64') { 'arm64' } else { 'x64' }
}

# Architectures: what will be built. Default: this PC's own, which plain `cargo build` targets.
function Assert-Msvc([string[]]$Architectures) {
    if (-not $Architectures) { $Architectures = @(Get-HostArch) }
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { throw 'cargo not found. Install Rust with rustup (https://rustup.rs).' }
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    $components = @{
        x64   = 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64'
        arm64 = 'Microsoft.VisualStudio.Component.VC.Tools.ARM64'
    }
    $names = @{ x64 = 'MSVC x64/x86 build tools'; arm64 = 'MSVC ARM64 build tools' }
    foreach ($arch in $Architectures) {
        $found = if (Test-Path $vswhere) { & $vswhere -latest -products * -requires $components[$arch] -property installationPath }
        if (-not $found) {
            throw "Visual Studio's $($names[$arch]) are not installed. In the Visual Studio Installer (Visual Studio or the Build Tools), add the Desktop development with C++ workload, with $($names[$arch]) and a Windows 11 SDK."
        }
    }
    $sdk = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    if (-not $env:WindowsSdkDir -and -not (Get-ChildItem $sdk -Filter rc.exe -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1)) {
        throw 'The Windows SDK (rc.exe) is not installed. Add a Windows 11 SDK in the Visual Studio Installer.'
    }
}
