$ErrorActionPreference = 'Stop'
function Test-Version($Path, $Version) {
    $dir = [IO.Path]::GetDirectoryName($Path)
    if (![IO.File]::Exists($Path)) { return $false }
    foreach ($item in 'C:\Program Files', $dir, $Path) {
        if ([IO.File]::GetAttributes($item) -band [IO.FileAttributes]::ReparsePoint) { return $false }
    }
    return [Diagnostics.FileVersionInfo]::GetVersionInfo($Path).ProductVersion -eq $Version
}
$mask = 0
if (Test-Version 'C:\Program Files\VIIPER\viiper.exe' '0.10.1') { $mask += 1 }
if (Test-Version 'C:\Program Files\USBip\usbip.exe' '0.9.8.1') { $mask += 2 }
Write-Output $mask
