[CmdletBinding()]
param(
    [string]$OutputDirectory = "",
    [string]$PlatformToolset = "v143"
)

$ErrorActionPreference = "Stop"
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
if ([string]::IsNullOrWhiteSpace($OutputDirectory)) {
    $OutputDirectory = Join-Path $repoRoot "artifacts\rccservice-release"
}

$contrib = $env:CONTRIB_PATH
if ([string]::IsNullOrWhiteSpace($contrib)) {
    throw "CONTRIB_PATH was not set"
}

function Get-VsInstallPath {
    $programFilesX86 = [Environment]::GetEnvironmentVariable("ProgramFiles(x86)")
    $vswhere = Join-Path $programFilesX86 "Microsoft Visual Studio/Installer/vswhere.exe"
    if (-not (Test-Path -LiteralPath $vswhere)) {
        throw "vswhere.exe was not found"
    }
    $vsInstall = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($vsInstall)) {
        throw "Visual Studio with C++ tools was not found"
    }
    return $vsInstall
}

function Ensure-AtlHeaders {
    $vsInstall = Get-VsInstallPath
    $toolsetRoot = Join-Path $vsInstall "VC/Tools/MSVC"
    $msvcDirectory = Get-ChildItem -LiteralPath $toolsetRoot -Directory |
        Sort-Object Name -Descending |
        Select-Object -First 1
    if (-not $msvcDirectory) {
        throw "No MSVC toolset directory was found under $toolsetRoot"
    }

    $atlHeader = Join-Path $msvcDirectory.FullName "atlmfc/include/atlbase.h"
    if (Test-Path -LiteralPath $atlHeader) {
        Write-Host "ATL headers found: $atlHeader"
        return
    }

    $programFilesX86 = [Environment]::GetEnvironmentVariable("ProgramFiles(x86)")
    $installer = Join-Path $programFilesX86 "Microsoft Visual Studio/Installer/setup.exe"
    $vswhere = Join-Path $programFilesX86 "Microsoft Visual Studio/Installer/vswhere.exe"
    $channelId = & $vswhere -latest -products * -property channelId
    if (-not (Test-Path -LiteralPath $installer) -or [string]::IsNullOrWhiteSpace($channelId)) {
        throw "ATL headers are missing and Visual Studio setup.exe could not be used to install them"
    }

    Write-Host "Installing Microsoft.VisualStudio.Component.VC.ATL"
    & $installer modify --installPath $vsInstall --channelId $channelId --add Microsoft.VisualStudio.Component.VC.ATL --quiet --norestart --nocache
    if ($LASTEXITCODE -notin @(0, 3010)) {
        throw "Visual Studio ATL install failed with exit code $LASTEXITCODE"
    }

    $deadline = (Get-Date).AddMinutes(10)
    while ((Get-Date) -lt $deadline -and -not (Test-Path -LiteralPath $atlHeader)) {
        Start-Sleep -Seconds 10
    }
    if (-not (Test-Path -LiteralPath $atlHeader)) {
        throw "ATL header atlbase.h did not appear after installing the ATL component"
    }
}

function New-EmptyWin32Library {
    param(
        [Parameter(Mandatory = $true)][string]$LibraryPath
    )

    $vsInstall = Get-VsInstallPath
    $vsDevCmd = Join-Path $vsInstall "Common7/Tools/VsDevCmd.bat"
    if (-not (Test-Path -LiteralPath $vsDevCmd)) {
        throw "VsDevCmd.bat was not found at $vsDevCmd"
    }

    $work = Join-Path $env:RUNNER_TEMP "dxerr9-stub"
    if ([string]::IsNullOrWhiteSpace($env:RUNNER_TEMP)) {
        $work = Join-Path $repoRoot "artifacts\dxerr9-stub"
    }
    New-Item -ItemType Directory -Force -Path $work | Out-Null
    $source = Join-Path $work "dxerr9_stub.c"
    Set-Content -LiteralPath $source -Value "void rbx_dxerr9_stub(void) {}" -Encoding ascii

    $libraryDirectory = Split-Path -Parent $LibraryPath
    New-Item -ItemType Directory -Force -Path $libraryDirectory | Out-Null
    $command = "`"$vsDevCmd`" -arch=x86 -host_arch=x86 && cl /nologo /c `"$source`" /Fo:`"$work\dxerr9_stub.obj`" && lib /nologo /OUT:`"$LibraryPath`" `"$work\dxerr9_stub.obj`""
    cmd.exe /c $command
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $LibraryPath)) {
        throw "Failed to create stub library $LibraryPath"
    }
}

function Copy-IfExists {
    param(
        [Parameter(Mandatory = $true)][string]$Source,
        [Parameter(Mandatory = $true)][string]$Destination
    )
    if (Test-Path -LiteralPath $Source) {
        $destinationDirectory = Split-Path -Parent $Destination
        if (-not [string]::IsNullOrWhiteSpace($destinationDirectory)) {
            New-Item -ItemType Directory -Force -Path $destinationDirectory | Out-Null
        }
        Copy-Item -LiteralPath $Source -Destination $Destination -Force
        return $true
    }
    return $false
}

Ensure-AtlHeaders

$sdlSource = Join-Path $contrib "SDL2.0.4\include"
$sdlAlias = Join-Path $contrib "SDL2\include"
if ((Test-Path -LiteralPath $sdlSource) -and -not (Test-Path -LiteralPath $sdlAlias)) {
    New-Item -ItemType Directory -Force -Path (Join-Path $contrib "SDL2") | Out-Null
    New-Item -ItemType Junction -Path $sdlAlias -Target $sdlSource | Out-Null
}

$vmpSource = Join-Path $contrib "VMProtectWin_2.13"
$vmpAlias = Join-Path $contrib "VMProtectWin"
if ((Test-Path -LiteralPath $vmpSource) -and -not (Test-Path -LiteralPath $vmpAlias)) {
    New-Item -ItemType Junction -Path $vmpAlias -Target $vmpSource | Out-Null
}

$dxerrLib = Join-Path $contrib "dxsdk\lib\dxerr9.lib"
if (-not (Test-Path -LiteralPath $dxerrLib)) {
    New-EmptyWin32Library -LibraryPath $dxerrLib
}

$opensslInclude = Join-Path $contrib "openssl\include"
$curlInclude = Join-Path $contrib "windows\x86\curl\curl-7.43.0\include"
$sdkInclude = Join-Path $contrib "SDK\Include"
$sdkLib = Join-Path $contrib "SDK\Lib"
if (-not (Test-Path (Join-Path $opensslInclude "openssl\ssl.h"))) { throw "OpenSSL headers missing at $opensslInclude" }
if (-not (Test-Path (Join-Path $curlInclude "curl\curl.h"))) { throw "curl headers missing at $curlInclude" }
$env:INCLUDE = "$opensslInclude;$curlInclude;$sdkInclude;$env:INCLUDE"
$env:LIB = "$sdkLib;$(Join-Path $contrib 'dxsdk\lib');$env:LIB"

New-Item -ItemType Directory -Force -Path $OutputDirectory | Out-Null
$logDirectory = Join-Path $repoRoot "build-logs"
New-Item -ItemType Directory -Force -Path $logDirectory | Out-Null

$rccRootBin = (Join-Path $OutputDirectory "bin").TrimEnd("\") + "\"
$msbuildLog = Join-Path $logDirectory "rccservice-release-msbuild.log"
$ciProps = Join-Path $repoRoot "RCCService\RCCService.CI.props"
$solution = Join-Path $repoRoot "RCCService\RCCService.CI.sln"

& msbuild.exe $solution `
    /m /nologo /verbosity:normal /t:Build `
    /p:Configuration=Release `
    /p:Platform=Win32 `
    /p:PlatformToolset=$PlatformToolset `
    /p:TreatWarningAsError=false `
    /p:PreBuildEventUseInBuild=false `
    /p:PostBuildEventUseInBuild=false `
    /p:BuildProjectReferences=true `
    "/p:RCCServiceRootBin=$rccRootBin" `
    "/p:ForceImportAfterCppProps=$ciProps" `
    /fl /flp:LogFile=$msbuildLog`;Verbosity=normal`;Encoding=UTF-8

if ($LASTEXITCODE -ne 0) {
    Write-Host "===== MSBuild log (last 200 lines) ====="
    if (Test-Path $msbuildLog) {
        Get-Content $msbuildLog -Tail 200 | ForEach-Object { Write-Host $_ }
    }
    throw "RCCService Release compile/link failed with exit code $LASTEXITCODE"
}

$builtExe = Get-ChildItem -Path $OutputDirectory -Filter "RCCService.exe" -File -Recurse | Select-Object -First 1
if (-not $builtExe) {
    Get-ChildItem -LiteralPath $OutputDirectory -Recurse -ErrorAction SilentlyContinue | Select-Object FullName, Length | Format-Table
    throw "MSBuild succeeded but RCCService.exe was not found under $OutputDirectory"
}

$payload = Join-Path $OutputDirectory "RCC\2016"
if (Test-Path -LiteralPath $payload) {
    Remove-Item -LiteralPath $payload -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $payload | Out-Null
Copy-Item -LiteralPath $builtExe.FullName -Destination (Join-Path $payload "RCCService.exe") -Force

$runtimeFiles = @(
    @{ Source = Join-Path $repoRoot "fmod\win32\fmod.dll"; Destination = "fmod.dll" },
    @{ Source = Join-Path $repoRoot "VMProtect\VMProtectSDK32.dll"; Destination = "VMProtectSDK32.dll" },
    @{ Source = Join-Path $repoRoot "RCCService\gameserver.txt"; Destination = "gameserver.txt" },
    @{ Source = Join-Path $repoRoot "RCCService\Mesa-7.8.1\lib\Release\OPENGL32.dll"; Destination = "OPENGL32.dll" },
    @{ Source = Join-Path $repoRoot "RCCService\Mesa-7.8.1\lib\Release\GLU32.dll"; Destination = "GLU32.dll" },
    @{ Source = Join-Path $repoRoot "RCCService\Mesa-7.8.1\lib\Release\OSMESA32.dll"; Destination = "OSMESA32.dll" }
)
foreach ($file in $runtimeFiles) {
    if (-not (Copy-IfExists -Source $file.Source -Destination (Join-Path $payload $file.Destination))) {
        Write-Host "WARNING: runtime file missing: $($file.Source)"
    }
}

$appSettingsSource = Join-Path $repoRoot "RCCService\AppSettings.xml"
[xml]$appSettings = Get-Content -LiteralPath $appSettingsSource
$appSettings.Settings.BaseUrl = "http://www.freblx.com"
$appSettings.Settings.ContentFolder = "content"
$appSettings.Save((Join-Path $payload "AppSettings.xml"))

Copy-Item -LiteralPath (Join-Path $repoRoot "content") -Destination (Join-Path $payload "content") -Recurse -Force
Copy-Item -LiteralPath (Join-Path $repoRoot "shaders") -Destination (Join-Path $payload "shaders") -Recurse -Force

$readme = @"
2016 RCCService payload for Arbiter

Copy the contents of this RCC\2016 folder to:
  Arbiter\RCC\2016\

Then start Arbiter. The SOAP namespace in this build is http://freblx.com/.
AppSettings.xml BaseUrl is http://www.freblx.com and ContentFolder is content.
"@
Set-Content -LiteralPath (Join-Path $payload "README.txt") -Value $readme -Encoding ascii

$exePath = Join-Path $payload "RCCService.exe"
$size = (Get-Item -LiteralPath $exePath).Length
"Built: $exePath ($size bytes)" | Tee-Object (Join-Path $logDirectory "rccservice-output.txt")
