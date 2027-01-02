param([string]$Exe = "target\debug\vab.exe", [switch]$InPlace)
$ErrorActionPreference = "Stop"
$Exe = (Resolve-Path $Exe).Path
if (Test-Path "$env:USERPROFILE\.cargo\bin") { $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH" }
$manifest = Join-Path (Split-Path -Parent $PSScriptRoot) "Cargo.toml"
$meta = cargo metadata --no-deps --format-version 1 --manifest-path $manifest | ConvertFrom-Json
$want = ($meta.packages | Where-Object { $_.name -eq "vab-server" }).version
if (-not $want) { throw "cannot read the workspace version from cargo metadata" }
$info = (Get-Item $Exe).VersionInfo
if ($info.FileVersion -ne $want -or $info.ProductVersion -ne $want) {
    throw "F-PKG-01: $Exe carries FileVersion '$($info.FileVersion)' / ProductVersion '$($info.ProductVersion)', the workspace version is '$want'"
}
$have = $info.FileVersion
if ($InPlace) { $root = Split-Path -Parent $Exe } else {
    $root = Join-Path $env:TEMP ("vab-smoke-" + [guid]::NewGuid().ToString("N").Substring(0, 8))
    New-Item -ItemType Directory $root | Out-Null
}
$port = 18000 + (Get-Random -Maximum 1000)
$base = "http://127.0.0.1:$port"
$exeArgs = @("--port", $port, "--no-browser"); if (-not $InPlace) { $exeArgs = @("--root", $root) + $exeArgs }
$p = Start-Process -FilePath $Exe -ArgumentList $exeArgs -PassThru -WindowStyle Hidden
try {
    for ($i = 0; $i -lt 50; $i++) { try { Invoke-RestMethod "$base/api/v1/health" | Out-Null; break } catch { Start-Sleep -Milliseconds 200 } }
    $h = Invoke-RestMethod "$base/api/v1/health"; if ($h.status -ne "ok") { throw "health" }
    $index = Invoke-WebRequest "$base/" -UseBasicParsing; if ($index.Content -notmatch "/assets/index-") { throw "UI missing" }
    function Call($method, $path, $body, $token) {
        $hdr = @{}; if ($token) { $hdr["Authorization"] = "Bearer $token" }
        if ($body) { Invoke-RestMethod -Method $method -Uri "$base$path" -Headers $hdr -ContentType "application/json; charset=utf-8" -Body ([Text.Encoding]::UTF8.GetBytes(($body | ConvertTo-Json -Depth 8))) }
        else { Invoke-RestMethod -Method $method -Uri "$base$path" -Headers $hdr }
    }
    Call POST "/api/v1/setup/data-files" @{ code = "smoke"; company_name = "Cong ty Smoke"; tax_code = "0101234567"; books_start_date = "2026-01-01"; admin_username = "admin"; admin_password = "matkhau-123" } | Out-Null
    $t = (Call POST "/api/v1/auth/login" @{ data = "smoke"; username = "admin"; password = "matkhau-123" }).token
    $v = Call POST "/api/v1/vouchers/save-and-post" @{ voucher_type = "PT"; voucher_date = "2026-03-02"; posting_date = "2026-03-02"; memo = "thu tien"; lines = @(@{ debit_code = "111"; credit_code = "511"; amount = 1500000 }) } $t
    if ($v.voucher.status -ne "posted") { throw "voucher not posted" }
    $tb = Call GET "/api/v1/reports/trial-balance?from=2026-03-01&to=2026-03-31" $null $t
    if (-not $tb.balanced) { throw "trial balance not balanced" }
    $ver = Call GET "/api/v1/system/verify" $null $t
    if (-not $ver.ok) { throw "verify failed" }
    Call POST "/api/v1/system/shutdown" $null $t | Out-Null
    if (-not $p.WaitForExit(15000)) { throw "process did not exit after shutdown" }
    $bk = Get-ChildItem (Join-Path $root "backups") -Filter "smoke-*.vab"
    if (-not $bk) { throw "no backup written on exit" }
    if (Test-Path (Join-Path $root ".vab.lock")) { throw "lock file left behind" }
    $logs = Get-ChildItem (Join-Path $root "logs") -Filter "vab-*.log" -ErrorAction SilentlyContinue
    if (-not $logs) { throw "no log file written" }
    "SMOKE OK: VAB $have, posted $($v.voucher.voucher_no), backup $($bk[0].Name), exit code $($p.ExitCode)"
}
finally {
    if (-not $p.HasExited) { $p.Kill() }
    Start-Sleep -Milliseconds 300
    if (-not $InPlace) { Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue }
}
