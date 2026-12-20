$ErrorActionPreference = 'Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows' -or
    $env:GITHUB_ACTIONS -ne 'true' -or $env:OCTO_DUAL -ne 'true') {
    throw 'Dedicated hosted Windows VM required'
}
$dir = 'C:\VirtualDisplayDriver'
$archive = Join-Path $env:RUNNER_TEMP 'display.zip'
$uri = 'https://www.amyuni.com/downloads/usbmmidd_v2.zip'
Invoke-WebRequest $uri -OutFile $archive
if ((Get-FileHash $archive -Algorithm SHA256).Hash -ne '629b51e9944762bae73948171c65d09a79595cf4c771a82ebc003fbba5b24f51') {
    throw 'Unexpected display driver archive'
}
if (Test-Path $dir) { throw 'A clean VM is required' }
Expand-Archive $archive $dir
$catalog = Get-AuthenticodeSignature "$dir\usbmmidd_v2\usbmmidd.cat"
if ($catalog.Status -ne 'Valid' -or $catalog.SignerCertificate.Subject -notmatch '^CN=Microsoft Windows Hardware Compatibility Publisher,') {
    throw "Invalid catalog signature $($catalog.Status) $($catalog.SignerCertificate.Subject)"
}
clang -std=c17 -Wall -Wextra -Werror crates/uia/guest/displays.c -o displays.exe -luser32 -lshcore
if ($LASTEXITCODE) { exit $LASTEXITCODE }
Push-Location "$dir\usbmmidd_v2"
try {
    .\deviceinstaller64.exe install usbmmIdd.inf usbmmidd
    if ($LASTEXITCODE) { throw "Display installation failed $LASTEXITCODE" }
    .\deviceinstaller64.exe enableidd 1
    if ($LASTEXITCODE) { throw "Display activation failed $LASTEXITCODE" }
} finally {
    Pop-Location
}
Start-Sleep -Seconds 4
$device = Get-PnpDevice -PresentOnly -Class Display | Where-Object FriendlyName -eq 'USB Mobile Monitor Virtual Display'
if ($device.Status -ne 'OK') { throw 'The test display is not ready' }
.\displays.exe
if ($LASTEXITCODE) { exit $LASTEXITCODE }
