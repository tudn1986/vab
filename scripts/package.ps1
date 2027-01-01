param([switch]$SkipBuild, [string]$OutDir = "")
$ErrorActionPreference = "Stop"
Set-Location (Split-Path -Parent $PSScriptRoot)
if (Test-Path "C:\tools\mingw64\bin") { $env:PATH = "C:\tools\mingw64\bin;$env:PATH" }
if (Test-Path "$env:USERPROFILE\.cargo\bin") { $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH" }
$meta = cargo metadata --no-deps --format-version 1 | ConvertFrom-Json
$version = ($meta.packages | Where-Object { $_.name -eq "vab-server" }).version
if (-not $version) { throw "cannot read the workspace version from cargo metadata" }
$dist = if ($OutDir) { $OutDir } else { Join-Path $PWD "dist" }
New-Item -ItemType Directory $dist -Force | Out-Null
$stamp = Get-Date -Format "yyyyMMdd-HHmmss"
$stage = Join-Path $dist "build-$stamp\VAB"
if (-not $SkipBuild) {
    cargo build --release --bin vab --bin vab-cli
    if ($LASTEXITCODE -ne 0) { throw "release build failed" }
}
New-Item -ItemType Directory $stage -Force | Out-Null
Copy-Item target\release\vab.exe (Join-Path $stage "VAB.exe")
Copy-Item target\release\vab-cli.exe (Join-Path $stage "vab-cli.exe")
foreach ($exe in "VAB.exe", "vab-cli.exe") {
    $info = (Get-Item (Join-Path $stage $exe)).VersionInfo
    if ($info.FileVersion -ne $version -or $info.ProductVersion -ne $version) {
        throw "$exe carries FileVersion '$($info.FileVersion)' / ProductVersion '$($info.ProductVersion)', expected '$version' (F-PKG-01); rebuild without -SkipBuild"
    }
}
foreach ($d in "data", "backups", "logs") {
    New-Item -ItemType Directory (Join-Path $stage $d) | Out-Null
    Copy-Item "packaging\$d.README.txt" (Join-Path $stage "$d\README.txt")
}
$guide = [IO.File]::ReadAllText((Join-Path $PWD "packaging\HUONG-DAN-CHAY.txt"), [Text.Encoding]::UTF8)
$guide = $guide.Replace("@VERSION@", $version)
if (-not $guide.StartsWith("VAB $version ") -or $guide.Contains("@VERSION@")) { throw "HUONG-DAN-CHAY.txt is not stamped with $version (F-PKG-02)" }
[IO.File]::WriteAllText((Join-Path $stage "HUONG-DAN-CHAY.txt"), $guide, (New-Object Text.UTF8Encoding $false))
Copy-Item LICENSE, NOTICE $stage
python scripts\third-party.py x86_64-pc-windows-msvc (Join-Path $stage "THIRD-PARTY-NOTICES.txt")
if ($LASTEXITCODE -ne 0) { throw "third-party notices failed" }
"Ma nguon cua ban VAB $version (GNU AGPL-3.0-or-later):`r`nhttps://github.com/tudn1986/vab/tree/v$version" | Set-Content (Join-Path $stage "MA-NGUON.txt") -Encoding ASCII

"VAB $version`r`nCommit: $(git rev-parse --short HEAD)`r`nBuilt: $(Get-Date -Format 'yyyy-MM-dd HH:mm')`r`nToolchain: $(rustc --version)" | Set-Content (Join-Path $stage "VERSION.txt") -Encoding ASCII
$sums = Get-ChildItem $stage -Recurse -File | Where-Object { $_.Name -ne "SHA256SUMS.txt" } | ForEach-Object {
    $rel = $_.FullName.Substring($stage.Length + 1)
    "{0}  {1}" -f (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower(), $rel
}
$sums | Set-Content (Join-Path $stage "SHA256SUMS.txt") -Encoding ASCII
$zip = Join-Path $dist "VAB-$version-win64-portable.zip"
Compress-Archive -Path $stage -DestinationPath $zip -Force
"{0}  {1}" -f (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower(), (Split-Path $zip -Leaf) | Set-Content "$zip.sha256" -Encoding ASCII
"Package: $zip ($([math]::Round((Get-Item $zip).Length / 1MB, 1)) MB)"
