& {
  Set-StrictMode -Version Latest
  $ErrorActionPreference = 'Stop'

  if ($env:OS -ne 'Windows_NT') {
    throw 'The PowerShell installer supports Windows only. Use install.sh on macOS or Linux.'
  }

  $architectureName = $env:PROCESSOR_ARCHITECTURE
  if (-not [string]::IsNullOrWhiteSpace($env:PROCESSOR_ARCHITEW6432)) {
    $architectureName = $env:PROCESSOR_ARCHITEW6432
  }

  switch ($architectureName) {
    'AMD64' { $architecture = 'x86_64' }
    'ARM64' { $architecture = 'aarch64' }
    default { throw "Unsupported CPU architecture: $architectureName. Ferriscope requires 64-bit Windows." }
  }

  $target = "$architecture-pc-windows-msvc"
  $archiveName = "ferriscope-$target.zip"
  $releaseBase = $env:FERRISCOPE_RELEASE_BASE_URL

  if ([string]::IsNullOrWhiteSpace($releaseBase)) {
    if (-not [string]::IsNullOrWhiteSpace($env:FERRISCOPE_VERSION)) {
      $version = $env:FERRISCOPE_VERSION.Trim()
      if ($version -notmatch '^[A-Za-z0-9._-]+$') {
        throw 'FERRISCOPE_VERSION contains unsupported characters.'
      }
      if (-not $version.StartsWith('v')) {
        $version = "v$version"
      }
      $releaseBase = "https://github.com/ferriscopedev/cli/releases/download/$version"
    } else {
      $releaseBase = 'https://github.com/ferriscopedev/cli/releases/latest/download'
    }
  } else {
    $releaseBase = $releaseBase.TrimEnd('/')
  }

  $localHttp = $releaseBase -match '^http://(127\.0\.0\.1|localhost)(:\d+)?(/|$)'
  if ($releaseBase -notmatch '^https://' -and -not $localHttp) {
    throw 'Release downloads must use HTTPS (HTTP is allowed only for local testing).'
  }

  $installDir = $env:FERRISCOPE_INSTALL_DIR
  if ([string]::IsNullOrWhiteSpace($installDir)) {
    $installDir = Join-Path $HOME '.local\bin'
  }

  $tempDir = Join-Path ([IO.Path]::GetTempPath()) ("ferriscope-install-" + [Guid]::NewGuid().ToString('N'))
  $staging = $null
  $oldTls = [Net.ServicePointManager]::SecurityProtocol
  [Net.ServicePointManager]::SecurityProtocol = $oldTls -bor [Net.SecurityProtocolType]::Tls12

  try {
    New-Item -ItemType Directory -Path $tempDir | Out-Null
    $archive = Join-Path $tempDir $archiveName
    $checksums = Join-Path $tempDir 'SHA256SUMS'

    Write-Host "Downloading Ferriscope CLI for $target..."
    try {
      Invoke-WebRequest -UseBasicParsing -Uri "$releaseBase/SHA256SUMS" -OutFile $checksums
    } catch {
      throw "Could not download SHA256SUMS from the release: $($_.Exception.Message)"
    }
    try {
      Invoke-WebRequest -UseBasicParsing -Uri "$releaseBase/$archiveName" -OutFile $archive
    } catch {
      throw "Could not download ${archiveName}: $($_.Exception.Message)"
    }

    $checksumContent = Get-Content -LiteralPath $checksums -Raw
    $archivePattern = [regex]::Escape($archiveName)
    $checksumMatch = [regex]::Match($checksumContent, "(?m)^([0-9A-Fa-f]{64})[ \t]+\*?$archivePattern\r?$")
    if (-not $checksumMatch.Success) {
      throw "SHA256SUMS has no valid entry for $archiveName."
    }

    $expected = $checksumMatch.Groups[1].Value.ToLowerInvariant()
    $actual = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
    if (-not [string]::Equals($expected, $actual, [StringComparison]::Ordinal)) {
      throw 'Archive checksum mismatch; the download may be corrupt or tampered with.'
    }

    $extractDir = Join-Path $tempDir 'extract'
    Expand-Archive -LiteralPath $archive -DestinationPath $extractDir
    $extracted = Join-Path $extractDir 'ferriscope.exe'
    if (-not (Test-Path -LiteralPath $extracted -PathType Leaf)) {
      throw 'The release archive does not contain ferriscope.exe.'
    }

    & $extracted version | Out-Null
    if ($LASTEXITCODE -ne 0) {
      throw 'The downloaded binary could not run on this system.'
    }

    New-Item -ItemType Directory -Force -Path $installDir | Out-Null
    $staging = Join-Path $installDir (".ferriscope-" + [Guid]::NewGuid().ToString('N') + '.tmp')
    Copy-Item -LiteralPath $extracted -Destination $staging
    $destination = Join-Path $installDir 'ferriscope.exe'
    Move-Item -LiteralPath $staging -Destination $destination -Force
    $staging = $null

    Write-Host 'Installed Ferriscope CLI:'
    & $destination version
    if ($LASTEXITCODE -ne 0) {
      throw 'The installed binary failed its version check.'
    }

    $pathEntries = $env:Path -split [IO.Path]::PathSeparator
    if ($pathEntries -notcontains $installDir) {
      $env:Path = "$installDir$([IO.Path]::PathSeparator)$env:Path"
      Write-Host "`nFerriscope was added to PATH for this session."
      Write-Host "Add $installDir to your user PATH to use it in new terminals."
    }
  } finally {
    [Net.ServicePointManager]::SecurityProtocol = $oldTls
    if ($null -ne $staging) {
      Remove-Item -LiteralPath $staging -Force -ErrorAction SilentlyContinue
    }
    if (Test-Path -LiteralPath $tempDir) {
      Remove-Item -LiteralPath $tempDir -Recurse -Force -ErrorAction SilentlyContinue
    }
  }
}
