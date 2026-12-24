# Build Qt 4.8.5 for the Windows Studio contrib layout.
# Expected layout: $env:CONTRIB_PATH\Qt\4.8.5\win_VS2012
$ErrorActionPreference = "Stop"

$contrib = $env:CONTRIB_PATH
if ([string]::IsNullOrWhiteSpace($contrib)) {
  throw "CONTRIB_PATH was not set"
}

$prefix = Join-Path $contrib "Qt\4.8.5\win_VS2012"
$moc = Join-Path $prefix "bin\moc.exe"
$coreLib = Join-Path $prefix "lib\QtCore4.lib"
$guiLib = Join-Path $prefix "lib\QtGui4.lib"
$webkitLib = Join-Path $prefix "lib\QtWebKit4.lib"
if ((Test-Path $moc) -and (Test-Path $coreLib) -and (Test-Path $guiLib) -and (Test-Path $webkitLib)) {
  Write-Host "Qt 4.8.5 already prepared at $prefix"
  exit 0
}

$archive = Join-Path $env:RUNNER_TEMP "qt-everywhere-opensource-src-4.8.5.zip"
$uri = "https://download.qt.io/archive/qt/4.8/4.8.5/qt-everywhere-opensource-src-4.8.5.zip"
Invoke-WebRequest -Uri $uri -OutFile $archive
$expectedMd5 = "d0c366ddf9796256e168ccce6b087175"
$actualMd5 = (Get-FileHash -Path $archive -Algorithm MD5).Hash.ToLowerInvariant()
if ($actualMd5 -ne $expectedMd5) {
  throw "Qt 4.8.5 archive MD5 mismatch: $actualMd5"
}

$extract = Join-Path $env:RUNNER_TEMP "qt-4.8.5-extract"
if (Test-Path $extract) { Remove-Item $extract -Recurse -Force }
New-Item -ItemType Directory -Force -Path $extract | Out-Null
Expand-Archive -Path $archive -DestinationPath $extract -Force
$source = Join-Path $extract "qt-everywhere-opensource-src-4.8.5"
if (-not (Test-Path (Join-Path $source "configure.exe"))) {
  throw "Qt 4.8.5 source is missing configure.exe"
}

$vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
if (-not (Test-Path $vswhere)) { throw "vswhere.exe was not found" }
$vsPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if ([string]::IsNullOrWhiteSpace($vsPath)) { throw "Visual Studio C++ tools were not found" }
$vcvars = Join-Path $vsPath "VC\Auxiliary\Build\vcvars32.bat"
if (-not (Test-Path $vcvars)) { throw "vcvars32.bat was not found at $vcvars" }

if (-not (Get-Command perl.exe -ErrorAction SilentlyContinue)) {
  throw "perl.exe is required to configure Qt 4.8.5"
}

$jomDir = Join-Path $env:RUNNER_TEMP "jom"
$jomZip = Join-Path $env:RUNNER_TEMP "jom.zip"
Invoke-WebRequest -Uri "https://download.qt.io/official_releases/jom/jom.zip" -OutFile $jomZip
if (Test-Path $jomDir) { Remove-Item $jomDir -Recurse -Force }
Expand-Archive -Path $jomZip -DestinationPath $jomDir -Force
$jom = Get-ChildItem -Path $jomDir -Filter "jom.exe" -Recurse -File | Select-Object -First 1
if (-not $jom) { throw "jom.exe was not found in the Qt jom archive" }

New-Item -ItemType Directory -Force -Path $prefix | Out-Null
$configureCmd = @"
call "$vcvars"
cd /d "$source"
configure.exe -opensource -confirm-license -release -shared -platform win32-msvc2012 -prefix "$prefix" -opengl desktop -nomake examples -nomake tests -nomake demos -webkit -no-qt3support
if errorlevel 1 exit /b 1
"$($jom.FullName)"
if errorlevel 1 exit /b 1
"$($jom.FullName)" install
if errorlevel 1 exit /b 1
"@
$configureScript = Join-Path $env:RUNNER_TEMP "build-qt-4.8.5.cmd"
Set-Content -Path $configureScript -Value $configureCmd -Encoding ascii
cmd.exe /c "`"$configureScript`""
if ($LASTEXITCODE -ne 0) {
  throw "Qt 4.8.5 configure/build/install failed with exit code $LASTEXITCODE"
}

foreach ($required in @($moc, $coreLib, $guiLib, $webkitLib, (Join-Path $prefix "bin\uic.exe"), (Join-Path $prefix "bin\rcc.exe"), (Join-Path $prefix "lib\QtNetwork4.lib"), (Join-Path $prefix "lib\QtXml4.lib"), (Join-Path $prefix "lib\qtmain.lib"))) {
  if (-not (Test-Path $required)) {
    throw "Qt 4.8.5 install is missing $required"
  }
}

$qtAlias = Join-Path $contrib "qt"
if (-not (Test-Path $qtAlias)) {
  New-Item -ItemType Junction -Path $qtAlias -Target (Join-Path $contrib "Qt") | Out-Null
}

Write-Host "Qt 4.8.5 installed at $prefix"
