# Dot-source from PowerShell to use this workstation's portable tools.
$tools = Join-Path $PSScriptRoot '.local'
$vc = "$tools\msvc\Contents\VC\Tools\MSVC\14.44.35207"
$kit = "$tools\winkit\c"
if (Test-Path "$tools\cargo\bin\rustup.exe") {
    $env:CARGO_HOME = "$tools\cargo"
    $env:RUSTUP_HOME = "$tools\rustup"
    $env:Path = "$env:CARGO_HOME\bin;$env:Path"
}
if (Test-Path "$vc\bin\Hostx64\x64\link.exe") {
    $inc = "$kit\Include\10.0.26100.0"
    $env:Path = "$vc\bin\Hostx64\x64;$kit\bin\10.0.26100.0\x64;$env:Path"
    $env:LIB = "$vc\lib\x64;$kit\um\x64;$kit\ucrt\x64"
    $env:INCLUDE = "$vc\include;$inc\ucrt;$inc\shared;$inc\um;$inc\winrt"
}
