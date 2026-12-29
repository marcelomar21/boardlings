# Boardlings installer for Windows. Works in Windows PowerShell 5.1 and PowerShell 7. No administrator rights needed.
#   irm https://github.com/marcelomar21/boardlings/releases/latest/download/install.ps1 | iex
# Options, when saved to a file: -NoStart, -Uninstall
# BOARDLINGS_VERSION picks a version. BOARDLINGS_BASE_URL picks another origin.
#
# Everything lives in one function called on the last line, so a download cut in half runs nothing.
# Errors are thrown, never "exit", so the terminal stays open.

function Install-Boardlings {
  param([switch]$NoStart, [switch]$Uninstall)

  $DefaultOrigin = 'https://github.com/marcelomar21/boardlings/releases' # boardlings:origin

  $ErrorActionPreference = 'Stop'
  $ProgressPreference = 'SilentlyContinue'
  Set-StrictMode -Version 2

  if ([Environment]::OSVersion.Platform -ne 'Win32NT') { throw 'boardlings: this script is for Windows. Use install.sh on macOS and Linux.' }
  if (-not $env:LOCALAPPDATA) { throw 'boardlings: LOCALAPPDATA is not set.' }
  $dir = Join-Path $env:LOCALAPPDATA 'Boardlings'
  $bin = Join-Path $dir 'bin'
  $exe = Join-Path $bin 'boardlings.exe'

  # Reads and writes the raw value, so entries such as %USERPROFILE%\bin stay as they are.
  function Edit-UserPath([scriptblock]$Change) {
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
    try {
      $old = [string]$key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
      $kind = if ($key.GetValueNames() -contains 'Path') { $key.GetValueKind('Path') } else { [Microsoft.Win32.RegistryValueKind]::ExpandString }
      $new = [string](& $Change $old)
      if ($new -ceq $old) { return $false }
      $key.SetValue('Path', $new, $kind)
    } finally { $key.Dispose() }
    # Clearing a variable that does not exist tells open programs that the environment changed.
    [Environment]::SetEnvironmentVariable('BOARDLINGS_PATH_NOTICE', $null, 'User')
    return $true
  }

  function Test-Address([Uri]$Uri) {
    if ($Uri.Scheme -eq 'https') { return $true }
    return ($Uri.Scheme -eq 'http' -and @('127.0.0.1', 'localhost') -contains $Uri.Host -and $script:BoardlingsLoopback)
  }

  # Follows redirects by hand, to refuse one that leaves https.
  function Get-File([string]$Address, [string]$To) {
    $uri = [Uri]$Address
    for ($hop = 0; $hop -lt 8; $hop++) {
      if (-not (Test-Address $uri)) { throw 'boardlings: the download address must use https.' }
      $request = [Net.HttpWebRequest][Net.WebRequest]::Create($uri)
      $request.AllowAutoRedirect = $false
      $request.UserAgent = 'boardlings-installer'
      $request.Timeout = 30000
      try { $response = $request.GetResponse() } catch { throw "boardlings: could not download $Address. Check your connection and try again. $($_.Exception.Message)" }
      try {
        $code = [int]$response.StatusCode
        if ($code -ge 300 -and $code -lt 400) { $uri = New-Object Uri($uri, $response.Headers['Location']); continue }
        $in = $response.GetResponseStream()
        $out = [IO.File]::Create($To)
        try { $in.CopyTo($out) } finally { $out.Dispose(); $in.Dispose() }
        return
      } finally { $response.Dispose() }
    }
    throw "boardlings: too many redirects for $Address."
  }

  if ($Uninstall) {
    if (Test-Path -LiteralPath $exe) {
      $ok = $false
      try { & $exe disconnect 2>&1 | Out-Null; $ok = ($LASTEXITCODE -eq 0) } catch { $ok = $false }
      if (-not $ok) { Write-Host 'Could not disconnect T3 Code. If it was connected, revoke Boardlings there, in Settings, Sharing & access.' }
      try { Remove-Item -LiteralPath $exe -Force } catch { throw 'boardlings: could not remove the program. Close Boardlings and try again.' }
      Write-Host "Removed $exe."
    } else { Write-Host "Boardlings is not in $bin." }
    Get-ChildItem -LiteralPath $bin -Filter 'boardlings.exe.old*' -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
    if ((Test-Path -LiteralPath $bin) -and -not (Get-ChildItem -LiteralPath $bin -Force)) { Remove-Item -LiteralPath $bin -Force }
    $changed = Edit-UserPath { param($p) (@($p -split ';') | Where-Object { $_ -ne $bin }) -join ';' }
    if ($changed) { Write-Host 'Removed Boardlings from your PATH.' }
    Write-Host 'Your cards were kept. To delete them too, install again and run: boardlings uninstall --purge'
    return
  }

  if (-not [Environment]::Is64BitOperatingSystem) { throw 'boardlings: a 64-bit Windows is needed.' }
  $origin = if ($env:BOARDLINGS_BASE_URL) { $env:BOARDLINGS_BASE_URL } else { $DefaultOrigin }
  $origin = $origin.TrimEnd('/')
  $script:BoardlingsLoopback = $origin -match '^http://(127\.0\.0\.1|localhost)([:/]|$)'
  if (-not ($origin -match '^https://.' -or $script:BoardlingsLoopback)) { throw 'boardlings: the download address must use https.' }
  $version = if ($env:BOARDLINGS_VERSION) { $env:BOARDLINGS_VERSION -replace '^v', '' } else { 'latest' }
  if ($version -notmatch '^[0-9A-Za-z.-]+$') { throw 'boardlings: BOARDLINGS_VERSION should look like 0.1.0.' }
  $base = if ($version -eq 'latest') { "$origin/latest/download" } else { "$origin/download/v$version" }
  $package = 'boardlings-windows-x64.zip'

  # Windows PowerShell 5.1 may start without TLS 1.2.
  $tls = [Net.ServicePointManager]::SecurityProtocol
  if ($tls -ne 0) { [Net.ServicePointManager]::SecurityProtocol = $tls -bor [Net.SecurityProtocolType]::Tls12 }

  $tmp = Join-Path ([IO.Path]::GetTempPath()) ('boardlings-' + [Guid]::NewGuid().ToString('N'))
  New-Item -ItemType Directory -Path $tmp | Out-Null
  $staged = Join-Path $bin ('.boardlings-' + [Guid]::NewGuid().ToString('N') + '.exe')
  try {
    Write-Host "Downloading Boardlings ($version, windows-x64)"
    $sums = Join-Path $tmp 'SHA256SUMS'
    $zip = Join-Path $tmp $package
    Get-File "$base/SHA256SUMS" $sums
    Get-File "$base/$package" $zip

    # Stops unless the list has exactly one entry for the file and it matches.
    $entries = @(Get-Content -LiteralPath $sums | Where-Object { $_ -cmatch ('^[0-9a-f]{64} [ *]' + [Regex]::Escape($package) + '$') })
    if ($entries.Count -ne 1) { throw "boardlings: SHA256SUMS has no valid entry for $package. Nothing was installed." }
    $got = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($got -cne $entries[0].Substring(0, 64)) {
      Remove-Item -LiteralPath $zip -Force
      throw "boardlings: the checksum of $package does not match. The download was deleted and nothing was installed."
    }

    New-Item -ItemType Directory -Path $bin -Force | Out-Null
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::OpenRead($zip)
    try {
      $entry = $archive.GetEntry('boardlings.exe')
      if ($null -eq $entry) { throw 'boardlings: the package does not have the program.' }
      [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $staged, $true)
    } finally { $archive.Dispose() }

    $installed = & $staged --version
    if ($LASTEXITCODE -ne 0) { throw 'boardlings: the program does not run on this system. Nothing was changed.' }

    # A running program cannot be overwritten on Windows, but it can be renamed.
    Get-ChildItem -LiteralPath $bin -Filter 'boardlings.exe.old*' | Remove-Item -Force -ErrorAction SilentlyContinue
    $old = $null
    if (Test-Path -LiteralPath $exe) {
      $old = $exe + '.old' + [Guid]::NewGuid().ToString('N')
      Move-Item -LiteralPath $exe -Destination $old
    }
    try { Move-Item -LiteralPath $staged -Destination $exe } catch {
      if ($old) { Move-Item -LiteralPath $old -Destination $exe }
      throw
    }
    if ($old) { Remove-Item -LiteralPath $old -Force -ErrorAction SilentlyContinue }
  } finally {
    Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
    if (Test-Path -LiteralPath $staged) { Remove-Item -LiteralPath $staged -Force -ErrorAction SilentlyContinue }
  }
  Write-Host "Installed $installed in $bin."

  $changed = Edit-UserPath { param($p) if (@($p -split ';') -contains $bin) { $p } elseif ($p) { $p.TrimEnd(';') + ';' + $bin } else { $bin } }
  if ($changed) { Write-Host 'Added it to your PATH. Open a new terminal to use the boardlings command.' }
  if (@($env:Path -split ';') -notcontains $bin) { $env:Path = $env:Path.TrimEnd(';') + ';' + $bin }

  if ($NoStart) { Write-Host 'Run it with: boardlings'; return }
  Write-Host 'Opening Boardlings. Press Ctrl+C to stop it.'
  & $exe
}

Install-Boardlings @args
