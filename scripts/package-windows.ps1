#Requires -Version 5.1
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidatePattern('^[0-9]+(\.[0-9]+){2,3}\z')]
    [string]$Version,

    [Parameter(Mandatory)]
    [ValidateNotNullOrEmpty()]
    [string]$OutputDirectory
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$output = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)
$fileName = "agent-mcp-v$Version-windows-x64.zip"
$archivePath = Join-Path $output $fileName
$checksumPath = "$archivePath.sha256"
if ((Test-Path -LiteralPath $archivePath) -or (Test-Path -LiteralPath $checksumPath)) {
    throw "The archive or checksum already exists in $output"
}

$files = @(
    'AGENTS.md'
    'README.md'
    'README.en.md'
    'THIRD_PARTY_NOTICES.md'
    'agent-android/LICENSE'
    'agent-android/README.md'
    'agent-browser/LICENSE'
    'agent-browser/cli/src/native/a11y/LICENSE-axe-core-THIRD-PARTY.txt'
    'agent-browser/cli/src/native/a11y/LICENSE-axe-core.txt'
    'agent-desktop/LICENSE'
    'bin/agent-android.exe'
    'bin/agent-browser.exe'
    'bin/agent-desktop.exe'
    'customizations/README.md'
    'customizations/contracts.json'
    'customizations/windows-only.json'
    'docs/compatibility.md'
    'docs/services.md'
    'docs/strict-background.gif'
    'docs/windows.md'
    'skills/agent-mcp/SKILL.md'
)

foreach ($tree in @('bin/skill-data', 'bin/skills')) {
    $files += Get-ChildItem -LiteralPath (Join-Path $root $tree) -Recurse -File |
        ForEach-Object { $_.FullName.Substring($root.Length + 1).Replace('\', '/') }
}
[Array]::Sort($files, [StringComparer]::Ordinal)

$inputs = [ordered]@{}
foreach ($relativePath in $files) {
    $source = Join-Path $root $relativePath
    $inputs.Add("agent-mcp/$relativePath", @{
        Path = $source
        Hash = (Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash
    })
}

Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
[IO.Directory]::CreateDirectory($output) | Out-Null
$stage = Join-Path $output ('.package-' + [guid]::NewGuid().ToString('N'))
$stageArchive = "$stage.zip"
$stageChecksum = "$stage.sha256"
try {
    $zip = [IO.Compression.ZipFile]::Open($stageArchive, [IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($name in $inputs.Keys) {
            $entry = $zip.CreateEntry($name, [IO.Compression.CompressionLevel]::Optimal)
            $entry.LastWriteTime = [DateTimeOffset]::new(1980, 1, 1, 0, 0, 0, [TimeSpan]::Zero)
            $stream = $entry.Open()
            try {
                $source = [IO.File]::OpenRead($inputs[$name].Path)
                try { $source.CopyTo($stream) }
                finally { $source.Dispose() }
            }
            finally {
                $stream.Dispose()
            }
        }
    }
    finally {
        $zip.Dispose()
    }

    $zip = [IO.Compression.ZipFile]::OpenRead($stageArchive)
    try {
        if ($zip.Entries.Count -ne $inputs.Count) {
            throw 'Unexpected number of files in the archive.'
        }
        foreach ($name in $inputs.Keys) {
            $entry = $zip.GetEntry($name)
            if (-not $entry) { throw "Missing ZIP entry $name" }
            $stream = $entry.Open()
            try {
                if ((Get-FileHash -InputStream $stream -Algorithm SHA256).Hash -ne $inputs[$name].Hash) {
                    throw "SHA-256 mismatch for $name"
                }
            }
            finally {
                $stream.Dispose()
            }
        }
    }
    finally {
        $zip.Dispose()
    }

    $digest = (Get-FileHash -LiteralPath $stageArchive -Algorithm SHA256).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText($stageChecksum, "$digest  $fileName`n", [Text.Encoding]::ASCII)
    [IO.File]::Move($stageArchive, $archivePath)
    try {
        [IO.File]::Move($stageChecksum, $checksumPath)
    }
    catch {
        [IO.File]::Delete($archivePath)
        throw
    }
}
finally {
    [IO.File]::Delete($stageArchive)
    [IO.File]::Delete($stageChecksum)
}

[pscustomobject]@{
    Archive = $archivePath
    Checksum = $checksumPath
    SHA256 = $digest
    Files = $inputs.Count
}
