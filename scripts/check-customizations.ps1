[CmdletBinding()]
param(
    [ValidateSet('agent-browser', 'agent-desktop')]
    [string[]]$Project = @('agent-browser', 'agent-desktop'),
    [switch]$SourceOnly
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$contracts = Get-Content -LiteralPath (Join-Path $root 'customizations/contracts.json') -Encoding UTF8 -Raw | ConvertFrom-Json
$windowsOnly = Get-Content -LiteralPath (Join-Path $root 'customizations/windows-only.json') -Encoding UTF8 -Raw | ConvertFrom-Json
$notices = [IO.File]::ReadAllText((Join-Path $root 'THIRD_PARTY_NOTICES.md'))
$issues = New-Object 'System.Collections.Generic.List[string]'
foreach ($name in $Project) {
    $folder = Join-Path $root $name
    $checks = $contracts.$name
    if (!$windowsOnly.$name) { throw "Missing Windows scope for $name" }
    foreach ($excluded in $windowsOnly.$name) {
        if (Test-Path -LiteralPath (Join-Path $folder $excluded)) {
            $issues.Add("$name/$excluded is outside the Windows build. Review the imported files.")
        }
    }
    if (!$checks -or !@($checks.PSObject.Properties).Count) { throw "No local contracts defined for $name" }
    $manifest = if ($name -eq 'agent-browser') { 'cli/Cargo.toml' } else { 'Cargo.toml' }
    $cargo = [IO.File]::ReadAllText((Join-Path $folder $manifest))
    $version = [regex]::Match($cargo, '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
    $section = [regex]::Match($notices, "(?ms)^## $name\r?\n(.*?)(?=^## |\z)").Groups[1].Value
    if (!$version -or $section -notmatch ('(?m)^- Snapshot: \[v' + [regex]::Escape($version) + '\].*\x60[0-9a-f]{40}\x60')) {
        $issues.Add("$name $version is missing a matching upstream version and commit in THIRD_PARTY_NOTICES.md")
    }
    foreach ($check in $checks.PSObject.Properties) {
        $file = Join-Path $folder $check.Name
        if (!(Test-Path -LiteralPath $file -PathType Leaf)) {
            $issues.Add("Missing local file $file")
            continue
        }
        $source = [IO.File]::ReadAllText($file)
        if ($name -eq 'agent-desktop' -and $check.Name -eq 'crates/windows/src/system/background.rs' -and
            $source -match 'GetForegroundWindow|ensure_not_foreground') {
            $issues.Add("$file must not block targeted delivery when the user brings the window forward.")
        }
        foreach ($token in $check.Value) {
            if (!$source.Contains($token)) { $issues.Add("$file lost $token") }
        }
    }
}
if ($issues.Count) {
    throw ("Local customization check failed. Review the merge against customizations/README.md.`n" + ($issues -join "`n"))
}
Write-Host "Local source checks passed for $($Project -join ', ')"
if ($SourceOnly) { return }
foreach ($name in $Project) {
    & (Join-Path $PSScriptRoot 'test-customizations.ps1') -Project $name -Executable (Join-Path $root "bin/$name.exe")
}
if ($Project -contains 'agent-browser') {
    foreach ($name in 'skills', 'skill-data') {
        $sourceDir = Join-Path $root "agent-browser/$name"
        $copyDir = Join-Path $root "bin/$name"
        $files = @(Get-ChildItem -LiteralPath $sourceDir -Recurse -File -Force)
        if ($files.Count -ne @(Get-ChildItem -LiteralPath $copyDir -Recurse -File -Force).Count) {
            throw "Resource count mismatch in $copyDir"
        }
        foreach ($file in $files) {
            $copy = Join-Path $copyDir $file.FullName.Substring($sourceDir.Length + 1)
            if ((Get-FileHash -LiteralPath $copy).Hash -ne (Get-FileHash -LiteralPath $file.FullName).Hash) {
                throw "Stale browser resource $copy"
            }
        }
    }
    Write-Host 'Browser skill copies match their sources.'
}
