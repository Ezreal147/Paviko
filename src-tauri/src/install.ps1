# Embedded at build time. Only a fixed component name precedes this script.
$ErrorActionPreference = 'Stop'
$env:PSModulePath = Join-Path $PSHOME 'Modules'
$env:Path = 'C:\Windows\System32;C:\Windows'
$root = 'C:\Program Files'
if ((Get-Item -LiteralPath $root).Attributes -band [IO.FileAttributes]::ReparsePoint) { exit 23 }
if ($component -eq 'viiper') {
    $url = 'https://github.com/Alia5/VIIPER/releases/download/v0.10.1/viiper-windows-amd64.exe'
    $hash = '813509c17016934e0ed9349c4ff03ab1ad8ba23503aa8c3a9c1b4120f4abdd7f'
    $publisher = 'Peter Repukat'
} elseif ($component -eq 'usbip') {
    $url = 'https://github.com/vadimgrn/usbip-win2/releases/download/v.0.9.8.1/USBip-0.9.8.1-x64.exe'
    $hash = '38cad6d4432b52d5bb9409d9ad03b72fdffc4ada4cd3a48fbeca1a2752a8518a'
    $publisher = 'Cloudyne Systems (Scheibling Consulting AB)'
} else { exit 23 }

# Use a new administrator-managed directory, never a user-writable staging path.
$stage = New-Item -ItemType Directory -Path (Join-Path $root ('Paviko-' + [guid]::NewGuid()))
$file = Join-Path $stage.FullName 'package.exe'
$failure = 21
try {
    $ProgressPreference = 'SilentlyContinue'
    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $file -TimeoutSec 120
    $failure = 22
    if (!(Test-Package $file $hash $publisher)) { exit 22 }
    $failure = 23
    if ($component -eq 'viiper') {
        $dir = Join-Path $root 'VIIPER'
        if (!(Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Path $dir | Out-Null }
        if ((Get-Item -LiteralPath $dir).Attributes -band [IO.FileAttributes]::ReparsePoint) { exit 23 }
        # Do not overwrite a different version or follow a linked destination.
        [IO.File]::Move($file, (Join-Path $dir 'viiper.exe'))
    } else {
        $dir = Join-Path $root 'USBip'
        if ((Test-Path -LiteralPath $dir) -and
            ((Get-Item -LiteralPath $dir).Attributes -band [IO.FileAttributes]::ReparsePoint)) { exit 23 }
        $setup = Start-Process -FilePath $file -WorkingDirectory $stage.FullName -ArgumentList '/TYPE=compact','/NORESTART' -PassThru -Wait
        if ($setup.ExitCode -in 2,5) { exit 20 }
        if ($setup.ExitCode -ne 0) { exit 24 }
    }
} catch { exit $failure }
finally {
    if ([IO.File]::Exists($file)) { [IO.File]::Delete($file) }
    [IO.Directory]::Delete($stage.FullName)
}
exit 0
