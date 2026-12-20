$ErrorActionPreference = 'Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows') {
    throw 'Dedicated hosted Windows VM required'
}
$dir = 'C:\VirtualDisplayDriver'
$archive = Join-Path $env:RUNNER_TEMP 'display.zip'
$uri = 'https://github.com/VirtualDrivers/Virtual-Display-Driver/releases/download/26.12.3/VirtualDisplayDriver-x64.Driver.Only.zip'
Invoke-WebRequest $uri -OutFile $archive
if ((Get-FileHash $archive -Algorithm SHA256).Hash -ne '9238068c6288e05445381e7bfb111d71e1a554d44f5f9293d5156d181c83c066') {
    throw 'Unexpected display driver archive'
}
if (Test-Path $dir) { throw 'A clean VM is required' }
Expand-Archive $archive $dir
$catalog = Get-AuthenticodeSignature "$dir\MttVDD.cat"
if ($catalog.Status -ne 'Valid' -or $catalog.SignerCertificate.Subject -notmatch 'CN=Microsoft Windows Hardware Compatibility Publisher,') {
    throw "Invalid catalog signature $($catalog.Status) $($catalog.SignerCertificate.Subject)"
}
[xml]$settings = Get-Content -Raw "$dir\vdd_settings.xml"
$settings.SelectSingleNode('/vdd_settings/monitors/count').InnerText = '1'
foreach ($mode in @($settings.vdd_settings.resolutions.resolution)) {
    if ($mode.width -ne '3840') { [void]$mode.ParentNode.RemoveChild($mode) }
}
$settings.Save("$dir\vdd_settings.xml")
clang -std=c17 -Wall -Wextra -Werror crates/uia/guest/displays.c -o displays.exe -luser32 -lsetupapi -lnewdev -lshcore
if ($LASTEXITCODE) { exit $LASTEXITCODE }
.\displays.exe --install
if ($LASTEXITCODE) { exit $LASTEXITCODE }
Start-Sleep -Seconds 4
Get-PnpDevice -Class Display -PresentOnly | Select-Object Status,FriendlyName
.\displays.exe
if ($LASTEXITCODE) {
    DisplaySwitch.exe /extend
    Start-Sleep -Seconds 5
    .\displays.exe
}
