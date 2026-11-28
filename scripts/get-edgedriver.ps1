# Downloads the Microsoft Edge WebDriver that matches the installed WebView2
# runtime into .tools\msedgedriver\ (used by `npm run e2e`).
# Run again whenever WebView2 updates (symptom: "session not created").
#
#   powershell -ExecutionPolicy Bypass -File scripts\get-edgedriver.ps1

$ErrorActionPreference = "Stop"
$keys = @(
  "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
  "HKCU:\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
)
$version = $null
foreach ($k in $keys) { if (Test-Path $k) { $version = (Get-ItemProperty $k).pv; break } }
if (-not $version) { throw "WebView2 runtime not found." }
if ($version -notmatch '^\d+(\.\d+){3}$') { throw "Unexpected WebView2 version '$version'." }

$dir = Join-Path $PSScriptRoot "..\.tools\msedgedriver"
New-Item -ItemType Directory -Force $dir | Out-Null
$zip = Join-Path $dir "edgedriver.zip"
$url = "https://msedgedriver.microsoft.com/$version/edgedriver_win64.zip"
Write-Host "WebView2 $version -> downloading $url"
Invoke-WebRequest -Uri $url -OutFile $zip -UseBasicParsing
Expand-Archive -Path $zip -DestinationPath $dir -Force

$exe = Join-Path $dir "msedgedriver.exe"
$sig = Get-AuthenticodeSignature $exe
if ($sig.Status -ne "Valid" -or $sig.SignerCertificate.Subject -notmatch "O=Microsoft Corporation") {
  Remove-Item $exe -Force
  throw "msedgedriver.exe signature check failed ($($sig.Status)); file removed."
}
& $exe --version
