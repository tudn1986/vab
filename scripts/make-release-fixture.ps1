param(
    [Parameter(Mandatory = $true)][string]$Zip,
    [Parameter(Mandatory = $true)][string]$Release,
    [Parameter(Mandatory = $true)][int]$SchemaVersion,
    [string]$OutDir = ""
)
$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
if (-not $OutDir) { $OutDir = Join-Path $repo "crates\vab-testkit\tests\fixtures\releases" }
New-Item -ItemType Directory $OutDir -Force | Out-Null
$Zip = (Resolve-Path $Zip).Path
$tmp = Join-Path $env:TEMP ("vab-fixture-" + [guid]::NewGuid().ToString("N").Substring(0, 8))
New-Item -ItemType Directory $tmp | Out-Null
$p = $null
try {
    Expand-Archive -Path $Zip -DestinationPath $tmp
    $exe = (Get-ChildItem $tmp -Recurse -Filter "VAB.exe" | Select-Object -First 1).FullName
    if (-not $exe) { throw "VAB.exe not found in $Zip" }
    $versionLine = [string](Get-Content (Join-Path (Split-Path -Parent $exe) "VERSION.txt") -TotalCount 1)
    $root = Join-Path $tmp "run"
    $port = 18000 + (Get-Random -Maximum 1000)
    $base = "http://127.0.0.1:$port"
    $p = Start-Process -FilePath $exe -ArgumentList @("--root", $root, "--port", $port, "--no-browser") -PassThru -WindowStyle Hidden
    for ($i = 0; $i -lt 60; $i++) { try { Invoke-RestMethod "$base/api/v1/health" | Out-Null; break } catch { Start-Sleep -Milliseconds 200 } }
    if ((Invoke-RestMethod "$base/api/v1/health").status -ne "ok") { throw "health" }
    function Call($method, $path, $body, $token) {
        $hdr = @{}; if ($token) { $hdr["Authorization"] = "Bearer $token" }
        try {
            if ($body) { Invoke-RestMethod -Method $method -Uri "$base$path" -Headers $hdr -ContentType "application/json; charset=utf-8" -Body ([Text.Encoding]::UTF8.GetBytes(($body | ConvertTo-Json -Depth 8))) }
            else { Invoke-RestMethod -Method $method -Uri "$base$path" -Headers $hdr }
        }
        catch {
            $detail = ""
            if ($_.ErrorDetails -and $_.ErrorDetails.Message) { $detail = $_.ErrorDetails.Message }
            elseif ($_.Exception.Response) { $detail = (New-Object IO.StreamReader($_.Exception.Response.GetResponseStream())).ReadToEnd() }
            throw "$method $path failed: $($_.Exception.Message) $detail"
        }
    }
    Call POST "/api/v1/setup/data-files" @{ code = "fixture"; company_name = "Fixture Co (synthetic, release $Release)"; tax_code = "0101234567"; books_start_date = "2026-01-01"; admin_username = "admin"; admin_password = "matkhau-123" } | Out-Null
    $t = (Call POST "/api/v1/auth/login" @{ data = "fixture"; username = "admin"; password = "matkhau-123" }).token
    $vouchers = @(
        @{ voucher_type = "PT"; voucher_date = "2026-03-02"; posting_date = "2026-03-02"; memo = "thu tien 1"; lines = @(@{ debit_code = "111"; credit_code = "511"; amount = 1500000 }) },
        @{ voucher_type = "PT"; voucher_date = "2026-03-09"; posting_date = "2026-03-09"; memo = "thu tien 2"; lines = @(@{ debit_code = "111"; credit_code = "511"; amount = 800000 }) },
        @{ voucher_type = "PC"; voucher_date = "2026-03-12"; posting_date = "2026-03-12"; memo = "chi tien"; lines = @(@{ debit_code = "6421"; credit_code = "111"; amount = 400000 }) }
    )
    $total = 0
    foreach ($v in $vouchers) {
        $r = Call POST "/api/v1/vouchers/save-and-post" $v $t
        if ($r.voucher.status -ne "posted") { throw "voucher not posted" }
        $total += $v.lines[0].amount
    }
    if (-not (Call GET "/api/v1/reports/trial-balance?from=2026-03-01&to=2026-03-31" $null $t).balanced) { throw "trial balance not balanced" }
    if (-not (Call GET "/api/v1/system/verify" $null $t).ok) { throw "verify failed" }
    Call POST "/api/v1/system/shutdown" $null $t | Out-Null
    if (-not $p.WaitForExit(20000)) { throw "process did not exit after shutdown" }
    $bk = Get-ChildItem (Join-Path $root "backups") -Filter "fixture-*.vab" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $bk) { throw "no backup written on exit" }
    Copy-Item $bk.FullName (Join-Path $OutDir "$Release.vab") -Force
    $expect = [ordered]@{
        release        = $Release
        packaged_as    = $versionLine
        schema_version = $SchemaVersion
        entries        = $vouchers.Count
        total_debit    = $total
        note           = "Synthetic data made by the packaged build of this release in a temporary folder; no real data."
    }
    $json = ($expect | ConvertTo-Json).Replace("`r`n", "`n") + "`n"
    [IO.File]::WriteAllText((Join-Path $OutDir "$Release.expect.json"), $json, (New-Object Text.UTF8Encoding $false))
    "fixture: $((Join-Path $OutDir "$Release.vab")) ($([math]::Round((Get-Item (Join-Path $OutDir "$Release.vab")).Length / 1KB)) KB), $versionLine, entries=$($vouchers.Count), total_debit=$total"
}
finally {
    if ($p -and -not $p.HasExited) { $p.Kill() }
    Start-Sleep -Milliseconds 300
    if ($tmp -like "$env:TEMP\vab-fixture-*" -and (Test-Path $tmp)) { Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue }
}
