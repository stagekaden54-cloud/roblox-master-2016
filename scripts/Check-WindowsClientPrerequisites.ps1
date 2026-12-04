[CmdletBinding()]
param([string]$ReportPath = "release-prerequisites-report.md", [switch]$FailOnMissing)
$ErrorActionPreference = "Stop"
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$projectPath = Join-Path $repoRoot "WindowsClient/WindowsClient.vcxproj"
$results = New-Object System.Collections.Generic.List[object]
function Add-Result { param([string]$Status,[string]$Area,[string]$Detail); $results.Add([pscustomobject]@{Status=$Status;Area=$Area;Detail=$Detail}) }
function Resolve-ProjectPath {
 param([string]$Value,[string]$ProjectDirectory)
 $expanded=$Value.Trim().Trim('"')
 if ([string]::IsNullOrWhiteSpace($expanded) -or $expanded -match '\$\(') { return $null }
 if ([System.IO.Path]::IsPathRooted($expanded)) { return $expanded }
 return [System.IO.Path]::GetFullPath((Join-Path $ProjectDirectory $expanded))
}
if (-not (Test-Path -LiteralPath $projectPath -PathType Leaf)) { throw "Required project file not found: $projectPath" }
$projectDirectory=Split-Path -Parent $projectPath
[xml]$project=Get-Content -LiteralPath $projectPath
$ns=New-Object System.Xml.XmlNamespaceManager($project.NameTable)
$ns.AddNamespace("m","http://schemas.microsoft.com/developer/msbuild/2003")
foreach($relative in @("Client_2012.sln","CustomBuildRules.props","buildshaders.bat","CoreScriptConverter2/tool/win32/BuildCoreScripts.bat","rsc.config")) {
 if(Test-Path -LiteralPath (Join-Path $repoRoot $relative)){Add-Result "PASS" "Repository input" "$relative exists"}else{Add-Result "MISSING" "Repository input" "$relative was not found"}
}
$toolsets=@($project.SelectNodes("//m:PlatformToolset",$ns)|ForEach-Object{$_.InnerText}|Sort-Object -Unique)
foreach($toolset in $toolsets){
 Add-Result "INFO" "Compiler toolset" "Project requests PlatformToolset $toolset"
 if($env:OS -eq "Windows_NT"){
  $pf=[Environment]::GetFolderPath("ProgramFilesX86")
  $toolsetPath=Join-Path $pf "MSBuild/Microsoft.Cpp/v4.0/$($toolset.ToUpperInvariant())"
  if(Test-Path -LiteralPath $toolsetPath){Add-Result "PASS" "Compiler toolset" "$toolset found at $toolsetPath"}else{Add-Result "MISSING" "Compiler toolset" "$toolset not found at standard MSBuild location; verify VS legacy components"}
 }else{Add-Result "INFO" "Compiler toolset" "Installation check skipped on non-Windows host"}
}
$contrib=$env:CONTRIB_PATH
if([string]::IsNullOrWhiteSpace($contrib)){Add-Result "NOT CONFIGURED" "CONTRIB_PATH" "Set CONTRIB_PATH to the third-party dependency root; external path checks skipped"}
elseif(-not(Test-Path -LiteralPath $contrib -PathType Container)){Add-Result "MISSING" "CONTRIB_PATH" "Configured dependency root does not exist: $contrib"}
else{Add-Result "PASS" "CONTRIB_PATH" "Dependency root exists"}
# Select configuration groups first, then compare their Condition attributes in PowerShell.
# This avoids building a dynamic XPath predicate from MSBuild's $(...) expressions.
$allConfigurationGroups=@($project.SelectNodes("//m:ItemDefinitionGroup",$ns))
foreach($configuration in @("Debug|Win32","Release|Win32")){
 $groups=@($allConfigurationGroups|Where-Object{$_.GetAttribute("Condition") -match [regex]::Escape($configuration)})
 if($groups.Count -eq 0){Add-Result "MISSING" "Project configuration" "$configuration ItemDefinitionGroup not found";continue}
 foreach($propertyName in @("AdditionalIncludeDirectories","AdditionalLibraryDirectories")){
  $nodes=@($groups|ForEach-Object{$_.SelectNodes(".//m:$propertyName",$ns)}|ForEach-Object{$_})
  foreach($node in $nodes){foreach($entry in ($node.InnerText -split ";")){
   $entry=$entry.Trim()
   if([string]::IsNullOrWhiteSpace($entry) -or $entry -match '^%\('){continue}
   if($entry -match '\$\(CONTRIB_PATH\)'){
    if([string]::IsNullOrWhiteSpace($contrib) -or -not(Test-Path -LiteralPath $contrib -PathType Container)){continue}
    $entry=$entry -replace '\$\(CONTRIB_PATH\)',$contrib
   }
   if($entry -match '\$\('){continue}
   $resolved=Resolve-ProjectPath -Value $entry -ProjectDirectory $projectDirectory
   if($null -eq $resolved){continue}
   if(Test-Path -LiteralPath $resolved){Add-Result "PASS" "$configuration $propertyName" $entry}else{Add-Result "MISSING" "$configuration $propertyName" $entry}
  }}
 }
}
# Presence-only checks: never read, print, copy, or execute protection files.
if(-not [string]::IsNullOrWhiteSpace($contrib) -and (Test-Path -LiteralPath $contrib -PathType Container)){
 foreach($relative in @("VMProtectWin_2.13/VMProtect_Con.exe","VMProtectWin_2.13/RobloxPlayer.exe.vmp","VMProtectWin_2.13/VMProtect.key")){
  if(Test-Path -LiteralPath (Join-Path $contrib $relative) -PathType Leaf){Add-Result "PRESENT" "Protection input (presence only)" "$relative exists; contents not inspected"}
  else{Add-Result "NOT FOUND" "Protection input (presence only)" "$relative not found"}
 }
}
$missingCount=@($results|Where-Object{$_.Status -eq "MISSING"}).Count
$reportFullPath = if ([System.IO.Path]::IsPathRooted($ReportPath)) { $ReportPath } else { Join-Path (Get-Location).Path $ReportPath }
$reportDirectory=Split-Path -Parent $reportFullPath
if($reportDirectory -and -not(Test-Path -LiteralPath $reportDirectory)){New-Item -ItemType Directory -Path $reportDirectory -Force|Out-Null}
$lines=New-Object System.Collections.Generic.List[string]
$lines.Add("# BLOCK16 Release Prerequisite Audit");$lines.Add("")
$lines.Add("Generated: $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss K)");$lines.Add("")
$lines.Add("Repository: $repoRoot");$lines.Add("")
$lines.Add("Missing checks: **$missingCount**");$lines.Add("")
$lines.Add("| Status | Area | Detail |");$lines.Add("|---|---|---|")
foreach($item in $results){$detail=$item.Detail -replace '\|','\|';$area=$item.Area -replace '\|','\|';$lines.Add("| $($item.Status) | $area | $detail |")}
$lines.Add("");$lines.Add("> Static presence/configuration audit only. It does not execute dependency binaries, inspect secret contents, prove ABI compatibility, or certify a Release build.")
$lines|Set-Content -LiteralPath $reportFullPath -Encoding UTF8
if($env:GITHUB_STEP_SUMMARY){$lines|Add-Content -LiteralPath $env:GITHUB_STEP_SUMMARY -Encoding UTF8}
Write-Host "BLOCK16 prerequisite audit report: $reportFullPath"
Write-Host "Missing checks: $missingCount"
if($FailOnMissing -and $missingCount -gt 0){exit 1}
