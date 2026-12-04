[CmdletBinding()]
param(
    [string]$ReportPath = "release-prerequisites-report.md",
    [switch]$FailOnMissing
)

$ErrorActionPreference = "Stop"
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$projectPath = Join-Path $repoRoot "WindowsClient/WindowsClient.vcxproj"
$projectDirectory = Split-Path -Parent $projectPath
$results = New-Object System.Collections.Generic.List[object]

function Add-Result {
    param([string]$Status, [string]$Area, [string]$Detail)
    $results.Add([pscustomobject]@{ Status = $Status; Area = $Area; Detail = $Detail })
}

function Expand-BuildPath {
    param([string]$Value)
    $value = $Value.Trim().Trim('"')
    if ([string]::IsNullOrWhiteSpace($value)) { return $null }
    if ($value -match '\$\(CONTRIB_PATH\)') {
        if ([string]::IsNullOrWhiteSpace($env:CONTRIB_PATH)) { return $null }
        $value = $value -replace '\$\(CONTRIB_PATH\)', [regex]::Escape($env:CONTRIB_PATH)
        $value = $value -replace [regex]::Escape($env:CONTRIB_PATH), [System.Text.RegularExpressions.MatchEvaluator]{ param($m) $env:CONTRIB_PATH }
    }
    if ($value -match '\$\(') { return $null }
    if ([System.IO.Path]::IsPathRooted($value)) { return [System.IO.Path]::GetFullPath($value) }
    return [System.IO.Path]::GetFullPath((Join-Path $projectDirectory $value))
}

function Get-ConfigNodes {
    param([xml]$Xml, [string]$Configuration)
    $manager = New-Object System.Xml.XmlNamespaceManager($Xml.NameTable)
    $manager.AddNamespace("m", "http://schemas.microsoft.com/developer/msbuild/2003")
    $all = @($Xml.SelectNodes("//m:ItemDefinitionGroup", $manager))
    $expected = [string]::Concat([char]39, '$(Configuration)|$(Platform)', [char]39, '==', [char]39, $Configuration, '|Win32', [char]39)
    return @($all | Where-Object { $_.GetAttribute("Condition") -eq $expected })
}

if (-not (Test-Path -LiteralPath $projectPath -PathType Leaf)) {
    throw "Required project file not found: $projectPath"
}

[xml]$project = Get-Content -LiteralPath $projectPath
$ns = New-Object System.Xml.XmlNamespaceManager($project.NameTable)
$ns.AddNamespace("m", "http://schemas.microsoft.com/developer/msbuild/2003")

# rsc.config is intentionally generated locally from the checked-in template.
foreach ($relative in @(
    "Client_2012.sln",
    "CustomBuildRules.props",
    "buildshaders.bat",
    "CoreScriptConverter2/tool/win32/BuildCoreScripts.bat",
    "CoreScriptConverter2/rsc.config.template"
)) {
    if (Test-Path -LiteralPath (Join-Path $repoRoot $relative) -PathType Leaf) {
        Add-Result "PASS" "Repository input" "$relative exists"
    } else {
        Add-Result "MISSING" "Repository input" "$relative was not found"
    }
}
if (Test-Path -LiteralPath (Join-Path $repoRoot "rsc.config") -PathType Leaf) {
    Add-Result "PRESENT" "Generated local config" "rsc.config exists; its script source paths are not inspected"
} else {
    Add-Result "INFO" "Generated local config" "rsc.config is not committed by design; create it locally from CoreScriptConverter2/rsc.config.template before a build"
}

# Confirm project references and publish-time inputs exist in the checkout.
foreach ($node in @($project.SelectNodes("//m:ProjectReference", $ns))) {
    $path = Expand-BuildPath $node.GetAttribute("Include")
    if ($null -eq $path) {
        Add-Result "UNVERIFIED" "Project reference" $node.GetAttribute("Include")
    } elseif (Test-Path -LiteralPath $path -PathType Leaf) {
        Add-Result "PASS" "Project reference" $node.GetAttribute("Include")
    } else {
        Add-Result "MISSING" "Project reference" $node.GetAttribute("Include")
    }
}
foreach ($node in @($project.SelectNodes("//m:PublishDLLDependency", $ns))) {
    $path = Expand-BuildPath $node.GetAttribute("Include")
    if ($null -eq $path) {
        Add-Result "UNVERIFIED" "Published runtime input" $node.GetAttribute("Include")
    } elseif (Test-Path -LiteralPath $path -PathType Leaf) {
        Add-Result "PASS" "Published runtime input" $node.GetAttribute("Include")
    } else {
        Add-Result "MISSING" "Published runtime input" $node.GetAttribute("Include")
    }
}

# Compiler toolset presence is checked only on Windows; the workflow itself runs on Windows.
$toolsets = @($project.SelectNodes("//m:PlatformToolset", $ns) | ForEach-Object { $_.InnerText } | Sort-Object -Unique)
foreach ($toolset in $toolsets) {
    Add-Result "INFO" "Compiler toolset" "Project requests PlatformToolset $toolset"
    if ($env:OS -eq "Windows_NT") {
        $vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio/Installer/vswhere.exe"
        if (Test-Path -LiteralPath $vswhere) {
            $installPath = & $vswhere -latest -products '*' -property installationPath
            $legacyTargets = Join-Path $installPath "MSBuild/Microsoft.Cpp/v4.0/V110"
            if ($installPath -and (Test-Path -LiteralPath $legacyTargets)) {
                Add-Result "PASS" "Compiler toolset" "Legacy v110 targets found under $installPath"
            } else {
                Add-Result "UNVERIFIED" "Compiler toolset" "Visual Studio is present, but v110 targets were not found at the expected location; verify VS2012 build tools"
            }
        } else {
            Add-Result "UNVERIFIED" "Compiler toolset" "vswhere.exe not found; the build job remains the authoritative toolset check"
        }
    } else {
        Add-Result "INFO" "Compiler toolset" "Installation check skipped on non-Windows host"
    }
}

if ([string]::IsNullOrWhiteSpace($env:CONTRIB_PATH)) {
    Add-Result "NOT CONFIGURED" "External dependencies" "CONTRIB_PATH is unset; external include, source, and library checks are reported as unverified"
} elseif (Test-Path -LiteralPath $env:CONTRIB_PATH -PathType Container) {
    Add-Result "PASS" "External dependencies" "CONTRIB_PATH root exists"
} else {
    Add-Result "MISSING" "External dependencies" "CONTRIB_PATH points to a missing directory"
}

foreach ($configuration in @("Debug", "Release")) {
    $groups = Get-ConfigNodes -Xml $project -Configuration $configuration
    if ($groups.Count -eq 0) {
        Add-Result "MISSING" "Project configuration" "$configuration|Win32 ItemDefinitionGroup not found"
        continue
    }

    $libraryDirectories = New-Object System.Collections.Generic.List[string]
    foreach ($group in $groups) {
        foreach ($propertyName in @("AdditionalIncludeDirectories", "AdditionalLibraryDirectories")) {
            foreach ($node in @($group.SelectNodes(".//m:$propertyName", $ns))) {
                foreach ($entry in ($node.InnerText -split ";")) {
                    $entry = $entry.Trim()
                    if ([string]::IsNullOrWhiteSpace($entry) -or $entry -match '^%\(') { continue }
                    $resolved = Expand-BuildPath $entry
                    if ($null -eq $resolved) {
                        if ($entry -match '\$\(CONTRIB_PATH\)') {
                            Add-Result "UNVERIFIED" "$configuration $propertyName" "$entry (CONTRIB_PATH unavailable)"
                        }
                        continue
                    }
                    if ($propertyName -eq "AdditionalLibraryDirectories") { $libraryDirectories.Add($resolved) }
                    if (Test-Path -LiteralPath $resolved -PathType Container) {
                        Add-Result "PASS" "$configuration $propertyName" $entry
                    } else {
                        Add-Result "MISSING" "$configuration $propertyName" $entry
                    }
                }
            }
        }

        foreach ($node in @($group.SelectNodes(".//m:Link/m:AdditionalDependencies", $ns))) {
            foreach ($dependency in ($node.InnerText -split ";")) {
                $dependency = $dependency.Trim()
                if ([string]::IsNullOrWhiteSpace($dependency) -or $dependency -match '^%\(') { continue }
                if ($dependency -match '\$\(') {
                    $resolvedDependency = Expand-BuildPath $dependency
                    if ($null -eq $resolvedDependency) {
                        Add-Result "UNVERIFIED" "$configuration linker input" "$dependency (contains an unresolved MSBuild property)"
                        continue
                    }
                    if (Test-Path -LiteralPath $resolvedDependency -PathType Leaf) {
                        Add-Result "PASS" "$configuration linker input" $dependency
                    } else {
                        Add-Result "MISSING" "$configuration linker input" $dependency
                    }
                    continue
                }
                if ([System.IO.Path]::IsPathRooted($dependency) -or $dependency.Contains("\")) {
                    $resolvedDependency = Expand-BuildPath $dependency
                    if ($null -ne $resolvedDependency -and (Test-Path -LiteralPath $resolvedDependency -PathType Leaf)) {
                        Add-Result "PASS" "$configuration linker input" $dependency
                    } else {
                        Add-Result "MISSING" "$configuration linker input" $dependency
                    }
                    continue
                }
                $found = $false
                foreach ($directory in $libraryDirectories) {
                    $candidate = Join-Path $directory $dependency
                    if (Test-Path -LiteralPath $candidate -PathType Leaf) { $found = $true; break }
                }
                if ($found) {
                    Add-Result "PASS" "$configuration linker input" "$dependency found in an explicit library directory"
                } else {
                    Add-Result "UNVERIFIED" "$configuration linker input" "$dependency not found in explicit project library directories; MSBuild/Windows SDK search paths may supply it"
                }
            }
        }
    }
}

# External source files compiled directly by this project are easy to overlook.
foreach ($node in @($project.SelectNodes("//m:ClCompile", $ns) | Where-Object { $_.GetAttribute("Include").StartsWith('$(CONTRIB_PATH)', [System.StringComparison]::OrdinalIgnoreCase) })) {
    $include = $node.GetAttribute("Include")
    $path = Expand-BuildPath $include
    if ($null -eq $path) {
        Add-Result "UNVERIFIED" "External source input" "$include (CONTRIB_PATH unavailable)"
    } elseif (Test-Path -LiteralPath $path -PathType Leaf) {
        Add-Result "PASS" "External source input" $include
    } else {
        Add-Result "MISSING" "External source input" $include
    }
}

# Presence only: never launch VMProtect or any other third-party executable.
if (-not [string]::IsNullOrWhiteSpace($env:CONTRIB_PATH) -and (Test-Path -LiteralPath $env:CONTRIB_PATH -PathType Container)) {
    foreach ($relative in @(
        "VMProtectWin_2.13/VMProtect_Con.exe",
        "VMProtectWin_2.13/RobloxPlayer.exe.vmp",
        "VMProtectWin_2.13/VMProtect.key"
    )) {
        if (Test-Path -LiteralPath (Join-Path $env:CONTRIB_PATH $relative) -PathType Leaf) {
            Add-Result "PRESENT" "Protection input (presence only)" "$relative exists; contents not inspected"
        } else {
            Add-Result "NOT FOUND" "Protection input (presence only)" "$relative not found"
        }
    }
}

$missingCount = @($results | Where-Object { $_.Status -eq "MISSING" }).Count
$unverifiedCount = @($results | Where-Object { $_.Status -eq "UNVERIFIED" -or $_.Status -eq "NOT CONFIGURED" }).Count
$reportFullPath = if ([System.IO.Path]::IsPathRooted($ReportPath)) { $ReportPath } else { Join-Path (Get-Location).Path $ReportPath }
$reportDirectory = Split-Path -Parent $reportFullPath
if ($reportDirectory -and -not (Test-Path -LiteralPath $reportDirectory)) {
    New-Item -ItemType Directory -Path $reportDirectory -Force | Out-Null
}

$lines = New-Object System.Collections.Generic.List[string]
$lines.Add("# BLOCK16 Release Dependency Verification")
$lines.Add("")
$lines.Add("Generated: $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss K')")
$lines.Add("")
$lines.Add("Repository: $repoRoot")
$lines.Add("")
$lines.Add("- Missing checks: **$missingCount**")
$lines.Add("- Unverified checks: **$unverifiedCount**")
$lines.Add("")
$lines.Add("| Status | Area | Detail |")
$lines.Add("|---|---|---|")
foreach ($item in $results) {
    $detail = $item.Detail -replace '\|', '\|'
    $area = $item.Area -replace '\|', '\|'
    $lines.Add("| $($item.Status) | $area | $detail |")
}
$lines.Add("")
$lines.Add("> Static inspection only. It does not execute dependency binaries, inspect secret contents, prove ABI compatibility, or certify a successful Release build. A real MSBuild Release build is still required.")
$lines | Set-Content -LiteralPath $reportFullPath -Encoding UTF8
if ($env:GITHUB_STEP_SUMMARY) { $lines | Add-Content -LiteralPath $env:GITHUB_STEP_SUMMARY -Encoding UTF8 }
Write-Host "BLOCK16 dependency verification report: $reportFullPath"
Write-Host "Missing checks: $missingCount; unverified checks: $unverifiedCount"
if ($FailOnMissing -and $missingCount -gt 0) { exit 1 }
