
param(
  [Parameter(Mandatory=$true)][string]$Uri,
  [Parameter(Mandatory=$true)][string]$ArchivePath,
  [Parameter(Mandatory=$true)][string]$Destination
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$request = [System.Net.WebRequest]::Create($Uri)
$request.Timeout = 60000
$request.ReadWriteTimeout = 60000
$response = $request.GetResponse()
$total = $response.ContentLength
$stream = $null
$file = $null
try {
  $stream = $response.GetResponseStream()
  $file = [System.IO.File]::Create($ArchivePath)
  $buffer = New-Object byte[] 65536
  $downloaded = [long]0
  $previous = [long]0
  $timer = [System.Diagnostics.Stopwatch]::StartNew()
  function Send-Progress([string]$stage, [long]$bytes, [long]$size, [double]$speed) {
    $knownSize = if ($size -gt 0) { $size } else { $null }
    $payload = @{ stage = $stage; downloadedBytes = $bytes; totalBytes = $knownSize; bytesPerSecond = $speed }
    [Console]::Out.WriteLine(($payload | ConvertTo-Json -Compress))
    [Console]::Out.Flush()
  }
  Send-Progress 'downloading' 0 $total 0
  while (($count = $stream.Read($buffer, 0, $buffer.Length)) -gt 0) {
    $file.Write($buffer, 0, $count)
    $downloaded += $count
    if ($timer.Elapsed.TotalSeconds -ge 0.5) {
      Send-Progress 'downloading' $downloaded $total (($downloaded - $previous) / $timer.Elapsed.TotalSeconds)
      $previous = $downloaded
      $timer.Restart()
    }
  }
  if ($total -gt 0 -and $downloaded -ne $total) { throw 'Incomplete download.' }
  Send-Progress 'extracting' $downloaded $total 0
}
finally {
  if ($file) { $file.Dispose() }
  if ($stream) { $stream.Dispose() }
  $response.Dispose()
}
Add-Type -AssemblyName System.IO.Compression.FileSystem
$archive = [System.IO.Compression.ZipFile]::OpenRead($ArchivePath)
$foundFfmpeg = $false
try {
  foreach ($entry in $archive.Entries) {
    $leaf = [System.IO.Path]::GetFileName($entry.FullName)
    $parentName = ''
    $parentPath = [System.IO.Path]::GetDirectoryName($entry.FullName)
    if (-not [string]::IsNullOrEmpty($parentPath)) {
      $parentName = [System.IO.Path]::GetFileName($parentPath)
    }
    $isBinContent = $parentName.Equals('bin', [StringComparison]::OrdinalIgnoreCase)
    $isFfmpeg = $leaf.Equals('ffmpeg.exe', [StringComparison]::OrdinalIgnoreCase)
    $isDll = $isBinContent -and $leaf.EndsWith('.dll', [StringComparison]::OrdinalIgnoreCase)
    if ($isFfmpeg -or $isDll) {
      $destinationPath = Join-Path $Destination $leaf
      $sourceStream = $entry.Open()
      $destinationStream = [System.IO.File]::Create($destinationPath)
      try { $sourceStream.CopyTo($destinationStream) }
      finally { $destinationStream.Dispose(); $sourceStream.Dispose() }
      if ($isFfmpeg) { $foundFfmpeg = $true }
    }
  }
}
finally { $archive.Dispose() }
if (-not $foundFfmpeg) {
  [Console]::Error.WriteLine('MAGIC_BOX_NO_FFMPEG_ENTRY')
  exit 12
}
