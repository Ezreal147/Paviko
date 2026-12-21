function Test-Package($Path, $Digest, $Publisher) {
    if ((Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -ne $Digest) { return $false }
    $signature = Get-AuthenticodeSignature -LiteralPath $Path
    return ($signature.Status -eq 'Valid' -and
        $signature.SignerCertificate.GetNameInfo('SimpleName', $false) -eq $Publisher)
}
