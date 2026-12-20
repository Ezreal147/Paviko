# Generate a local inventory for a Windows x64 developer build.
$ErrorActionPreference='Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    $rust = cargo metadata --offline --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Cargo metadata failed' }
    $js = pnpm licenses list --prod --json | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'pnpm licenses failed' }
    $items = @(
        foreach ($p in $rust.packages) {
            if ($p.source) {
                [pscustomobject]@{ ecosystem='cargo'; name=$p.name; version=$p.version; license=$p.license; root=(Split-Path $p.manifest_path) }
            }
        }
        foreach ($group in $js.psobject.Properties) {
            foreach ($p in $group.Value) {
                foreach ($path in $p.paths) {
                    $pkg = Get-Content -LiteralPath (Join-Path $path 'package.json') -Raw | ConvertFrom-Json
                    [pscustomobject]@{ ecosystem='npm'; name=$p.name; version=$pkg.version; license=$group.Name; root=$path }
                }
            }
        }
    ) | Sort-Object ecosystem,name,version -Unique
    $out=New-Item -ItemType Directory -Force target/delivery
    $items | Select-Object ecosystem,name,version,license | Export-Csv -Encoding utf8 (Join-Path $out 'dependencies.csv')
    $notices = [System.Text.StringBuilder]::new()
    [void]$notices.AppendLine("NS2 Pro - Windows x64 dependency inventory (includes build dependencies).")
    $texts=@{}
    foreach($item in $items) {
        $title="$($item.ecosystem) $($item.name) $($item.version) [$($item.license)]"
        $files=Get-ChildItem -LiteralPath $item.root -File | Where-Object Name -Match '^(LICENSE|LICENCE|NOTICE|COPYING|COPYRIGHT)([._-].+)?$'
        if (!$files) {
            # These Cargo packages omit the original repository's root license.
            $fileName = switch ("$($item.name)@$($item.version)") {
                'alloc-stdlib@0.3.0' { 'alloc-stdlib.txt' }
                'selectors@0.41.0' { 'MPL-2.0.txt' }
                'webview2-com@0.39.1' { 'webview2-rs.txt' }
                'webview2-com-sys@0.39.1' { 'webview2-rs.txt' }
                'webview2-com-macros@0.8.1' { 'webview2-rs.txt' }
            }
            if (!$fileName) { throw "Review license text manually for $title" }
            $files=Get-Item -LiteralPath (Join-Path $PSScriptRoot "licenses/$fileName")
        }
        foreach($file in $files) {
            $hash=(Get-FileHash -LiteralPath $file.FullName).Hash
            if(!$texts.ContainsKey($hash)) {$texts[$hash]=@{file=$file.FullName; packages=@()}}
            $texts[$hash].packages+=$title
        }
    }
    foreach($key in ($texts.Keys | Sort-Object)) {
        [void]$notices.AppendLine("`n============================================================")
        [void]$notices.AppendLine(($texts[$key].packages -join [Environment]::NewLine))
        [void]$notices.AppendLine([IO.File]::ReadAllText($texts[$key].file))
    }
    [void]$notices.AppendLine("Source for selectors 0.41.0: https://crates.io/crates/selectors/0.41.0")
    [IO.File]::WriteAllText((Join-Path $out 'THIRD-PARTY-NOTICES.txt'),$notices.ToString())
    Write-Output "$($items.Count) packages, $($texts.Count) distinct notice files"
} finally { Pop-Location }
