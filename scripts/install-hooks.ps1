Set-Location (Split-Path -Parent $PSScriptRoot)
Get-ChildItem scripts\hooks -File | ForEach-Object {
    $text = [IO.File]::ReadAllText($_.FullName).Replace("`r`n", "`n")
    [IO.File]::WriteAllText((Join-Path ".git\hooks" $_.Name), $text, (New-Object Text.UTF8Encoding $false))
    "installed hook: $($_.Name)"
}
