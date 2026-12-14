param([string]$Uri, [string]$Archive, [string]$Stage, [string]$ExpectedHash)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$request = [Net.WebRequest]::Create($Uri)
$request.Accept = 'application/octet-stream'
$request.UserAgent = 'Magic-Box'
$request.Timeout = 60000
$request.ReadWriteTimeout = 60000
$response = $request.GetResponse()
$inputStream = $null
$outputStream = $null
try {
  $inputStream = $response.GetResponseStream()
  $outputStream = [IO.File]::Create($Archive)
  $total = $response.ContentLength
  $buffer = New-Object byte[] 65536
  $done = [long]0
  $previous = [long]0
  $timer = [Diagnostics.Stopwatch]::StartNew()
  function Send-Progress([string]$stage, [long]$bytes, [long]$size, [double]$speed) {
    $knownSize = if ($size -gt 0) { $size } else { $null }
    $payload = @{ stage = $stage; downloadedBytes = $bytes; totalBytes = $knownSize; bytesPerSecond = $speed }
    [Console]::Out.WriteLine(($payload | ConvertTo-Json -Compress))
    [Console]::Out.Flush()
  }
  Send-Progress 'downloading' 0 $total 0
  while (($count = $inputStream.Read($buffer, 0, $buffer.Length)) -gt 0) {
    $outputStream.Write($buffer, 0, $count)
    $done += $count
    if ($timer.Elapsed.TotalSeconds -ge 0.5) {
      Send-Progress 'downloading' $done $total (($done - $previous) / $timer.Elapsed.TotalSeconds)
      $previous = $done
      $timer.Restart()
    }
  }
  if ($total -gt 0 -and $done -ne $total) { exit 12 }
  Send-Progress 'extracting' $done $total 0
}
finally {
  if ($outputStream) { $outputStream.Dispose() }
  if ($inputStream) { $inputStream.Dispose() }
  $response.Dispose()
}
if ((Get-FileHash -LiteralPath $Archive -Algorithm SHA256).Hash -ne $ExpectedHash) { exit 10 }
& "$env:SystemRoot\System32\tar.exe" -xzf $Archive -C $Stage bin/pdfium.dll
if ($LASTEXITCODE -ne 0) { exit 11 }
