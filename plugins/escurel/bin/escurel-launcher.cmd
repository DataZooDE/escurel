@echo off
setlocal
rem Self-bootstrapping Windows launcher for Escurel Claude Code & Codex plugins.
rem Honors ESCUREL_BIN, %LOCALAPPDATA%\escurel\bin\current\escurel.exe, PATH,
rem ESCUREL_RELEASE_BASE_URL, and verifies SHA256SUMS strictly before execution.
rem PowerShell emits diagnostics to stderr and returns only the resolved binary
rem path via stdout capture so the parent stdout stays clean for MCP JSON-RPC.

set "ESCUREL_RESOLVED="
set "ESCUREL_PREWARM=0"
if /I "%~1"=="--prewarm" (
  set "ESCUREL_PREWARM=1"
  shift
)

for /f "usebackq delims=" %%I in (`powershell.exe -NoProfile -ExecutionPolicy Bypass -Command ^
  "$ErrorActionPreference = 'Stop'; " ^
  "$ProgressPreference = 'SilentlyContinue'; " ^
  "function Log($m) { [Console]::Error.WriteLine('escurel-launcher: ' + $m) }; " ^
  "function Fail($m) { Log ('ERROR: ' + $m); exit 1 }; " ^
  "if ($env:ESCUREL_BIN) { if (-not (Test-Path -LiteralPath $env:ESCUREL_BIN -PathType Leaf)) { Fail ('ESCUREL_BIN not found: ' + $env:ESCUREL_BIN) }; Write-Output $env:ESCUREL_BIN; exit 0 }; " ^
  "$rawPinned = if ($env:ESCUREL_VERSION) { $env:ESCUREL_VERSION.Trim() } else { '' }; " ^
  "$pinned = if ($rawPinned -and $rawPinned.ToLowerInvariant() -ne 'latest') { $rawPinned } else { '' }; " ^
  "if ($pinned -and ($pinned -notmatch '^[0-9A-Za-z._+-]+$' -or $pinned -like '*..*' -or $pinned.StartsWith('-'))) { Fail ('invalid ESCUREL_VERSION: ' + $pinned) }; " ^
  "$baseLocal = if ($env:LOCALAPPDATA) { $env:LOCALAPPDATA } elseif ($env:USERPROFILE) { Join-Path $env:USERPROFILE 'AppData\Local' } else { Fail 'LOCALAPPDATA and USERPROFILE unset' }; " ^
  "$cacheRoot = Join-Path $baseLocal 'escurel\bin'; " ^
  "$currentBin = if ($pinned) { Join-Path $cacheRoot ($pinned + '\escurel.exe') } else { Join-Path $cacheRoot 'current\escurel.exe' }; " ^
  "if ($env:ESCUREL_FORCE_DOWNLOAD -ne '1' -and (Test-Path -LiteralPath $currentBin -PathType Leaf)) { Write-Output $currentBin; exit 0 }; " ^
  "if (-not $pinned -and $env:ESCUREL_FORCE_DOWNLOAD -ne '1') { $cmd = Get-Command escurel.exe -ErrorAction SilentlyContinue; if ($cmd) { Write-Output $cmd.Source; exit 0 } }; " ^
  "$baseUrl = if ($env:ESCUREL_RELEASE_BASE_URL) { $env:ESCUREL_RELEASE_BASE_URL.TrimEnd('/') } else { 'https://github.com/DataZooDE/escurel/releases' }; " ^
  "$releaseUrl = if ($pinned) { $baseUrl + '/download/v' + $pinned } else { $baseUrl + '/latest/download' }; " ^
  "New-Item -ItemType Directory -Force -Path $cacheRoot | Out-Null; " ^
  "$tmpDir = Join-Path $cacheRoot ('.tmp.' + [Guid]::NewGuid().ToString('N')); " ^
  "New-Item -ItemType Directory -Force -Path $tmpDir | Out-Null; " ^
  "try { " ^
  "  $sumsPath = Join-Path $tmpDir 'SHA256SUMS'; " ^
  "  Log ('downloading checksum manifest from ' + $releaseUrl + '/SHA256SUMS'); " ^
  "  Invoke-WebRequest -UseBasicParsing -Uri ($releaseUrl + '/SHA256SUMS') -OutFile $sumsPath; " ^
  "  $expectedSha = $null; $archiveName = $null; $version = $null; " ^
  "  foreach ($line in Get-Content -LiteralPath $sumsPath) { " ^
  "    if ($line -match '^([0-9a-fA-F]{64})\s+\*?\.?/?(escurel-([0-9A-Za-z._+-]+)-windows-amd64\.zip)$') { " ^
  "      $h = $matches[1].ToLower(); $n = $matches[2]; $v = $matches[3]; " ^
  "      if ($h -eq ('0' * 64) -or $n -like '*-project-memory.zip' -or $n -like '*..*') { continue }; " ^
  "      if ($pinned -and $v -ne $pinned) { continue }; " ^
  "      $expectedSha = $h; $archiveName = $n; $version = $v; break " ^
  "    } " ^
  "  }; " ^
  "  if (-not $archiveName) { Fail 'no matching windows-amd64.zip entry found in SHA256SUMS' }; " ^
  "  $archivePath = Join-Path $tmpDir $archiveName; " ^
  "  Log ('downloading ' + $archiveName + ' from ' + $releaseUrl + '/' + $archiveName); " ^
  "  Invoke-WebRequest -UseBasicParsing -Uri ($releaseUrl + '/' + $archiveName) -OutFile $archivePath; " ^
  "  $actualSha = (Get-FileHash -Algorithm SHA256 -LiteralPath $archivePath).Hash.ToLower(); " ^
  "  if ($actualSha -ne $expectedSha) { Fail ('SHA-256 verification failed for ' + $archiveName + ': expected ' + $expectedSha + ', got ' + $actualSha) }; " ^
  "  Log ('verified SHA-256 digest for ' + $archiveName); " ^
  "  $extractDir = Join-Path $tmpDir 'extract'; " ^
  "  Expand-Archive -LiteralPath $archivePath -DestinationPath $extractDir -Force; " ^
  "  $stagedDir = Join-Path $extractDir ('escurel-' + $version + '-windows-amd64'); " ^
  "  if (-not (Test-Path -LiteralPath (Join-Path $stagedDir 'escurel.exe'))) { Fail 'archive missing escurel.exe' }; " ^
  "  $versionDir = Join-Path $cacheRoot $version; " ^
  "  if (Test-Path -LiteralPath $versionDir) { " ^
  "    if ($env:ESCUREL_FORCE_DOWNLOAD -eq '1' -or -not (Test-Path -LiteralPath (Join-Path $versionDir 'escurel.exe') -PathType Leaf)) { " ^
  "      $oldDir = Join-Path $tmpDir ('old-' + $version); " ^
  "      Move-Item -LiteralPath $versionDir -Destination $oldDir; " ^
  "      try { Move-Item -LiteralPath $stagedDir -Destination $versionDir } catch { if (Test-Path -LiteralPath $oldDir) { Move-Item -LiteralPath $oldDir -Destination $versionDir }; throw } " ^
  "    } " ^
  "  } else { Move-Item -LiteralPath $stagedDir -Destination $versionDir }; " ^
  "  $currentDir = Join-Path $cacheRoot 'current'; " ^
  "  $currentTmp = Join-Path $cacheRoot ('.current.' + [Guid]::NewGuid().ToString('N')); " ^
  "  Copy-Item -LiteralPath $versionDir -Destination $currentTmp -Recurse -Force; " ^
  "  $currentOld = Join-Path $cacheRoot ('.old-current.' + [Guid]::NewGuid().ToString('N')); " ^
  "  try { " ^
  "    if (Test-Path -LiteralPath $currentDir) { Move-Item -LiteralPath $currentDir -Destination $currentOld }; " ^
  "    Move-Item -LiteralPath $currentTmp -Destination $currentDir; " ^
  "    $currentBin = Join-Path $currentDir 'escurel.exe' " ^
  "  } catch { " ^
  "    Log ('could not replace current (is escurel running?), using ' + $versionDir); " ^
  "    if ((Test-Path -LiteralPath $currentOld) -and -not (Test-Path -LiteralPath $currentDir)) { Move-Item -LiteralPath $currentOld -Destination $currentDir }; " ^
  "    $currentBin = Join-Path $versionDir 'escurel.exe' " ^
  "  }; " ^
  "  foreach ($d in $currentTmp, $currentOld) { if (Test-Path -LiteralPath $d) { Remove-Item -LiteralPath $d -Recurse -Force -ErrorAction SilentlyContinue } }; " ^
  "} finally { " ^
  "  if (Test-Path -LiteralPath $tmpDir) { Remove-Item -LiteralPath $tmpDir -Recurse -Force -ErrorAction SilentlyContinue } " ^
  "}; " ^
  "Write-Output $currentBin"`) do set "ESCUREL_RESOLVED=%%I"

if not defined ESCUREL_RESOLVED (
  exit /b 1
)
if "%ESCUREL_PREWARM%"=="1" (
  exit /b 0
)
"%ESCUREL_RESOLVED%" %*
exit /b %ERRORLEVEL%
