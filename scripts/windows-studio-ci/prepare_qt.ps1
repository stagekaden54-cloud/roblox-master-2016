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

function Update-QtSourceFile([string]$relativePath, [string]$oldText, [string]$newText) {
  $path = Join-Path $source $relativePath
  if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
    throw "Qt patch target missing: $relativePath"
  }
  $text = [IO.File]::ReadAllText($path) -replace "`r`n", "`n"
  $oldNorm = $oldText -replace "`r`n", "`n"
  $newNorm = $newText -replace "`r`n", "`n"
  if (-not $text.Contains($oldNorm)) {
    throw "Qt patch context missing in $relativePath"
  }
  [IO.File]::WriteAllText($path, $text.Replace($oldNorm, $newNorm))
}

# Qt 4.8.5 JavaScriptCore/WebKit headers conflict with MSVC 2015+ stdint/cstdint.
# The CI qmake platform stays win32-msvc2012, but the compiler is MSVC 2022, so
# drop the os-win32 compatibility headers entirely.
Update-QtSourceFile "src\3rdparty\javascriptcore\WebKit.pri" `
  "win32-msvc*|win32-icc: INCLUDEPATH += `$`$PWD/JavaScriptCore/os-win32" `
  "# os-win32 stdint headers omitted: MSVC 2022 provides stdint.h"
Update-QtSourceFile "src\3rdparty\webkit\Source\WebKit.pri" `
  "win32-msvc*|win32-icc: INCLUDEPATH += `$`$PWD/JavaScriptCore/os-win32" `
  "# os-win32 stdint headers omitted: MSVC 2022 provides stdint.h"

Update-QtSourceFile "src\3rdparty\javascriptcore\JavaScriptCore\wtf\StringExtras.h" `
  "inline int snprintf(char* buffer, size_t count, const char* format, ...)" `
  "#if _MSC_VER < 1900`r`ninline int snprintf(char* buffer, size_t count, const char* format, ...)"
Update-QtSourceFile "src\3rdparty\javascriptcore\JavaScriptCore\wtf\StringExtras.h" `
  "    return result;`r`n}`r`n`r`n#if COMPILER(MSVC7) || OS(WINCE)" `
  "    return result;`r`n}`r`n#endif`r`n`r`n#if COMPILER(MSVC7) || OS(WINCE)"

Update-QtSourceFile "src\3rdparty\webkit\Source\JavaScriptCore\wtf\StringExtras.h" `
  "inline int snprintf(char* buffer, size_t count, const char* format, ...)" `
  "#if _MSC_VER < 1900`r`ninline int snprintf(char* buffer, size_t count, const char* format, ...)"
Update-QtSourceFile "src\3rdparty\webkit\Source\JavaScriptCore\wtf\StringExtras.h" `
  "    return result;`r`n}`r`n`r`ninline double wtf_vsnprintf" `
  "    return result;`r`n}`r`n#endif`r`n`r`ninline double wtf_vsnprintf"

$typeTraitsOld = "    template<typename T> struct HasTrivialConstructor : public std::tr1::has_trivial_constructor<T> { };`n    template<typename T> struct HasTrivialDestructor : public std::tr1::has_trivial_destructor<T> { };"
$typeTraitsNew = "#if defined(_MSC_VER) && (_MSC_VER >= 1900)`n    template<typename T> struct HasTrivialConstructor : public std::is_trivially_default_constructible<T> { };`n    template<typename T> struct HasTrivialDestructor : public std::is_trivially_destructible<T> { };`n#else`n    template<typename T> struct HasTrivialConstructor : public std::tr1::has_trivial_constructor<T> { };`n    template<typename T> struct HasTrivialDestructor : public std::tr1::has_trivial_destructor<T> { };`n#endif"
Update-QtSourceFile "src\3rdparty\javascriptcore\JavaScriptCore\wtf\TypeTraits.h" $typeTraitsOld $typeTraitsNew
Update-QtSourceFile "src\3rdparty\webkit\Source\JavaScriptCore\wtf\TypeTraits.h" $typeTraitsOld $typeTraitsNew

Update-QtSourceFile "src\3rdparty\javascriptcore\JavaScriptCore\runtime\ArgList.h" `
  "        void operator delete(void*, size_t);" `
  "#if !(defined(_MSC_VER) && (_MSC_VER >= 1900))`r`n        void operator delete(void*, size_t);`r`n#endif"
Update-QtSourceFile "src\3rdparty\webkit\Source\JavaScriptCore\runtime\ArgList.h" `
  "        void operator delete(void*, size_t);" `
  "#if !(defined(_MSC_VER) && (_MSC_VER >= 1900))`r`n        void operator delete(void*, size_t);`r`n#endif"

$hashSetInsert = @"
        friend void deleteAllValues<>(const HashSet&);
        friend void fastDeleteAllValues<>(const HashSet&);

#if COMPILER(MSVC) && _MSC_VER >= 1700
        pair<iterator, bool> iterator_const_cast(const pair<typename HashTableType::iterator, bool>& p)
        {
            return make_pair(iterator(HashTableType::const_iterator(p.first)), p.second);
        }
#endif
        HashTableType m_impl;
"@
Update-QtSourceFile "src\3rdparty\webkit\Source\JavaScriptCore\wtf\HashSet.h" `
  "        friend void deleteAllValues<>(const HashSet&);`n        friend void fastDeleteAllValues<>(const HashSet&);`n`n        HashTableType m_impl;" `
  $hashSetInsert.TrimEnd()
Update-QtSourceFile "src\3rdparty\webkit\Source\JavaScriptCore\wtf\HashSet.h" `
  "        return m_impl.add(value);" `
  "#if COMPILER(MSVC) && _MSC_VER >= 1700`r`n        return iterator_const_cast(m_impl.add(value));`r`n#else`r`n        return m_impl.add(value);`r`n#endif"
Update-QtSourceFile "src\3rdparty\webkit\Source\JavaScriptCore\wtf\HashSet.h" `
  "        return m_impl.template addPassingHashCode<T, T, Adapter>(value, value);" `
  "#if COMPILER(MSVC) && _MSC_VER >= 1700`r`n        return iterator_const_cast(m_impl.template addPassingHashCode<T, T, Adapter>(value, value));`r`n#else`r`n        return m_impl.template addPassingHashCode<T, T, Adapter>(value, value);`r`n#endif"

# MSVC 2013+ already provides round/signbit; Qt 4.8.5 still redefines them.
Update-QtSourceFile "src\3rdparty\javascriptcore\JavaScriptCore\wtf\MathExtras.h" `
  "#if COMPILER(MSVC) || COMPILER(RVCT)" `
  "#if (COMPILER(MSVC) && _MSC_VER < 1800) || COMPILER(RVCT)"
Update-QtSourceFile "src\3rdparty\javascriptcore\JavaScriptCore\wtf\MathExtras.h" `
  "#if COMPILER(MSVC)`n`ninline bool isinf(double num)" `
  "#if COMPILER(MSVC) && _MSC_VER < 1800`n`ninline bool isinf(double num)"
Update-QtSourceFile "src\3rdparty\webkit\Source\JavaScriptCore\wtf\MathExtras.h" `
  "#if COMPILER(MSVC) || (COMPILER(RVCT) && !(RVCT_VERSION_AT_LEAST(3, 0, 0, 0)))" `
  "#if (COMPILER(MSVC) && _MSC_VER < 1800) || (COMPILER(RVCT) && !(RVCT_VERSION_AT_LEAST(3, 0, 0, 0)))"
Update-QtSourceFile "src\3rdparty\webkit\Source\JavaScriptCore\wtf\MathExtras.h" `
  "#if COMPILER(MSVC)`n// The 64bit version of abs()" `
  "#if COMPILER(MSVC) && _MSC_VER < 1800`n// The 64bit version of abs()"

Update-QtSourceFile "src\3rdparty\clucene\src\CLucene\StdHeader.h" `
  "#if !defined(LUCENE_DISABLE_HASHING) && defined(_CL_HAVE_HASH_MAP) && defined(_CL_HAVE_HASH_SET)`n	//hashing is all or nothing!`n	#include <hash_map>" `
  "#if !defined(LUCENE_DISABLE_HASHING) && defined(_CL_HAVE_HASH_MAP) && defined(_CL_HAVE_HASH_SET)`n	//hashing is all or nothing!`n	#if defined(_MSC_VER) && (_MSC_VER >= 1900)`n	#define _SILENCE_STDEXT_HASH_DEPRECATION_WARNINGS`n	#endif`n	#include <hash_map>"

Write-Host "Applied Qt 4.8.5 MSVC compatibility patches"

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
set CL=/D_SILENCE_STDEXT_HASH_DEPRECATION_WARNINGS /FS
cd /d "$source"
configure.exe -opensource -confirm-license -release -shared -platform win32-msvc2012 -prefix "$prefix" -opengl desktop -nomake examples -nomake tests -nomake demos -nomake tools -webkit -no-qt3support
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

foreach ($required in @(
    $moc,
    $coreLib,
    $guiLib,
    $webkitLib,
    (Join-Path $prefix "bin\uic.exe"),
    (Join-Path $prefix "bin\rcc.exe"),
    (Join-Path $prefix "lib\QtNetwork4.lib"),
    (Join-Path $prefix "lib\QtXml4.lib"),
    (Join-Path $prefix "lib\qtmain.lib"),
    (Join-Path $prefix "bin\QtCore4.dll"),
    (Join-Path $prefix "bin\QtGui4.dll"),
    (Join-Path $prefix "bin\QtNetwork4.dll"),
    (Join-Path $prefix "bin\QtXml4.dll"),
    (Join-Path $prefix "bin\QtWebKit4.dll"),
    (Join-Path $prefix "plugins\imageformats\qgif4.dll"),
    (Join-Path $prefix "plugins\imageformats\qjpeg4.dll")
  )) {
  if (-not (Test-Path $required)) {
    throw "Qt 4.8.5 install is missing $required"
  }
}
$phononDll = @(
  (Join-Path $prefix "bin\phonon4.dll"),
  (Join-Path $prefix "lib\phonon4.dll")
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $phononDll) {
  throw "Qt 4.8.5 install is missing phonon4.dll"
}

$qtAlias = Join-Path $contrib "qt"
if (-not (Test-Path $qtAlias)) {
  New-Item -ItemType Junction -Path $qtAlias -Target (Join-Path $contrib "Qt") | Out-Null
}

Write-Host "Qt 4.8.5 installed at $prefix"
