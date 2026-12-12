param(
    [switch]$Release,
    [switch]$SkipDesktop,
    [switch]$SkipBrowser,
    [switch]$SkipAndroid
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$imports = @()
if (-not $SkipDesktop) { $imports += 'agent-desktop' }
if (-not $SkipBrowser) { $imports += 'agent-browser' }
if ($imports.Count) {
    & (Join-Path $PSScriptRoot 'check-customizations.ps1') -Project $imports -SourceOnly
}

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    $cargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
    if (Test-Path (Join-Path $cargoBin 'cargo.exe')) {
        $env:Path = "$cargoBin;$env:Path"
    }
    else {
        throw 'cargo was not found. Install Rust from https://rustup.rs and reopen the terminal.'
    }
}

$cargoArgs = @('build')
if ($Release) {
    $cargoArgs += '--release'
}
$profile = if ($Release) { 'release' } else { 'debug' }
$binDir = Join-Path $root 'bin'
New-Item -ItemType Directory -Force -Path $binDir | Out-Null

function Invoke-Cargo {
    param([string]$Directory, [string[]]$Arguments)
    Push-Location $Directory
    try {
        & cargo @Arguments
        if ($LASTEXITCODE -ne 0) {
            throw "cargo $($Arguments -join ' ') failed with exit code $LASTEXITCODE"
        }
    }
    finally {
        Pop-Location
    }
}

function Assert-BuildPath {
    param([string]$Path)
    $absolute = [IO.Path]::GetFullPath($Path)
    if (!$absolute.StartsWith("$root\", [StringComparison]::OrdinalIgnoreCase)) { throw "Unexpected path $absolute" }
    while ($absolute -and $absolute -ne $root) {
        if ((Test-Path -LiteralPath $absolute) -and
            ((Get-Item -LiteralPath $absolute -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw "Refusing to replace linked build path $absolute"
        }
        $absolute = Split-Path -Parent $absolute
    }
}

# A running MCP server may keep its executable mapped. Stage and verify
# replacements before renaming the old files, without stopping that server.
function Publish-ImportedFiles {
    param([string]$Target, [System.Collections.IDictionary]$Files)
    Assert-BuildPath $Target
    $stage = Join-Path $Target ('publish-' + [guid]::NewGuid().ToString('N'))
    $pending = Join-Path $stage 'pending'
    $previous = Join-Path $stage 'previous'
    New-Item -ItemType Directory -Path $pending, $previous | Out-Null
    $undo = New-Object System.Collections.Stack
    foreach ($destination in $Files.Keys) {
        $source = $Files[$destination]
        $leaf = Split-Path -Leaf $destination
        $candidate = Join-Path $pending $leaf
        Assert-BuildPath $source
        Assert-BuildPath $destination
        Copy-Item -LiteralPath $source -Destination $candidate -Recurse -Force
        if ((Test-Path -LiteralPath $source -PathType Leaf) -and
            ((Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $candidate).Hash)) {
            throw "Staging failed for $source"
        }
    }
    try {
        foreach ($destination in $Files.Keys) {
            $leaf = Split-Path -Leaf $destination
            $candidate = Join-Path $pending $leaf
            $backup = Join-Path $previous $leaf
            if (Test-Path -LiteralPath $destination) {
                Move-Item -LiteralPath $destination -Destination $backup
                $undo.Push(@($backup, $destination))
            }
            Move-Item -LiteralPath $candidate -Destination $destination
            $undo.Push(@($destination, $candidate))
        }
    }
    catch {
        while ($undo.Count) {
            $move = $undo.Pop()
            Move-Item -LiteralPath $move[0] -Destination $move[1]
        }
        throw
    }
    Write-Host "Previous files saved in $previous"
}

if (-not $SkipDesktop) {
    $desktop = Join-Path $root 'agent-desktop'
    Invoke-Cargo -Directory $desktop -Arguments ($cargoArgs + @('-p', 'agent-desktop'))
    $desktopExe = Join-Path $desktop "target\$profile\agent-desktop.exe"
    $desktopEntry = Join-Path $binDir 'agent-desktop.exe'
    & (Join-Path $PSScriptRoot 'test-customizations.ps1') -Project agent-desktop -Executable $desktopExe
}

if (-not $SkipBrowser) {
    $browser = Join-Path $root 'agent-browser'
    Invoke-Cargo -Directory $browser -Arguments ($cargoArgs + @('--manifest-path', 'cli/Cargo.toml'))
    $browserExe = Join-Path $browser "cli\target\$profile\agent-browser.exe"
    & (Join-Path $PSScriptRoot 'test-customizations.ps1') -Project agent-browser -Executable $browserExe
}

if (-not $SkipDesktop) {
    Publish-ImportedFiles -Target (Join-Path $desktop 'target') -Files @{ $desktopEntry = $desktopExe }
    Write-Host "desktop: $desktopExe"
    Write-Host "entry:   $desktopEntry"
}

if (-not $SkipBrowser) {
    $arch = switch ($env:PROCESSOR_ARCHITECTURE) {
        'ARM64' { 'arm64' }
        default { 'x64' }
    }
    $browserBin = Join-Path $browser 'bin'
    New-Item -ItemType Directory -Force -Path $browserBin | Out-Null
    $launcherExe = Join-Path $browserBin "agent-browser-win32-$arch.exe"
    $browserEntry = Join-Path $binDir 'agent-browser.exe'
    $files = [ordered]@{ $launcherExe = $browserExe }
    foreach ($name in 'skill-data', 'skills') {
        $files[(Join-Path $binDir $name)] = Join-Path $browser $name
    }
    $files[$browserEntry] = $browserExe
    Publish-ImportedFiles -Target (Join-Path $browser 'cli\target') -Files $files
    Write-Host "browser: $browserExe"
    Write-Host "entry:   $browserEntry"
    Write-Host "skills:  $(Join-Path $binDir 'skill-data')"
    Write-Host "launcher: $launcherExe"
}

if (-not $SkipAndroid) {
    $android = Join-Path $root 'agent-android'
    Invoke-Cargo -Directory $android -Arguments $cargoArgs
    $androidExe = Join-Path $android "target\$profile\agent-android.exe"
    $androidEntry = Join-Path $binDir 'agent-android.exe'
    Copy-Item -Path $androidExe -Destination $androidEntry -Force
    Write-Host "android: $androidExe"
    Write-Host "entry:   $androidEntry"
}

Write-Host ''
$built = @()
if (-not $SkipDesktop) { $built += 'agent-desktop.exe' }
if (-not $SkipBrowser) { $built += 'agent-browser.exe' }
if (-not $SkipAndroid) { $built += 'agent-android.exe' }
foreach ($name in $built) {
    & (Join-Path $binDir $name) --version
}
