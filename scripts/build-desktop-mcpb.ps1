#Requires -Version 5.1
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [ValidatePattern('^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$')]
    [string]$Version,

    [Parameter(Mandatory = $true)]
    [string]$OutputDirectory,

    [ValidatePattern('^v[0-9]+(?:\.[0-9]+){2,3}$')]
    [string]$ReleaseTag = "v$Version"
)

$ErrorActionPreference = 'Stop'
if ([Environment]::OSVersion.Platform -ne 'Win32NT') {
    throw 'Build and test this Windows bundle on Windows.'
}
Add-Type -AssemblyName System.IO.Compression.FileSystem

function Assert-WindowsX64 {
    param([string]$Executable)

    $reader = [IO.BinaryReader]::new([IO.File]::OpenRead($Executable))
    try {
        if ($reader.ReadUInt16() -ne 0x5a4d) { throw 'Missing MZ executable signature.' }
        $reader.BaseStream.Position = 0x3c
        $reader.BaseStream.Position = $reader.ReadUInt32()
        if ($reader.ReadUInt32() -ne 0x4550 -or $reader.ReadUInt16() -ne 0x8664) {
            throw 'Expected a Windows x64 PE executable.'
        }
    }
    finally {
        $reader.Dispose()
    }
}

function Test-DesktopBundle {
    param([string]$Directory, [string]$Scratch)

    $manifest = Get-Content -LiteralPath (Join-Path $Directory 'manifest.json') -Raw | ConvertFrom-Json
    $config = $manifest.server.mcp_config
    if ($config.command -cne ('${__dirname}/' + $manifest.server.entry_point)) {
        throw 'The bundle command does not point to the packaged entry point.'
    }
    $executable = [IO.Path]::GetFullPath($config.command.Replace('${__dirname}', $Directory))
    if ($config.args.Count -ne 1 -or $config.args[0] -cne 'mcp') {
        throw 'The bundle must start a single stdio server.'
    }

    $start = [Diagnostics.ProcessStartInfo]::new()
    $start.FileName = $executable
    $start.Arguments = $config.args[0]
    $start.WorkingDirectory = $Scratch
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardInput = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $start.EnvironmentVariables.Clear()
    $start.EnvironmentVariables['SystemRoot'] = $env:SystemRoot
    $start.EnvironmentVariables['WINDIR'] = $env:SystemRoot
    $start.EnvironmentVariables['PATH'] = Join-Path $env:SystemRoot 'System32'
    foreach ($variable in @('HOME', 'USERPROFILE', 'AGENT_DESKTOP_HOME', 'APPDATA', 'LOCALAPPDATA', 'TEMP', 'TMP')) {
        $start.EnvironmentVariables[$variable] = $Scratch
    }
    foreach ($setting in $config.env.PSObject.Properties) {
        $start.EnvironmentVariables[$setting.Name] = $setting.Value
    }

    $requests = @(
        '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"desktop-mcpb-smoke","version":"1.0.0"}}}',
        '{"jsonrpc":"2.0","method":"notifications/initialized"}',
        '{"jsonrpc":"2.0","id":2,"method":"tools/list"}'
    )
    $utf8 = [Text.UTF8Encoding]::new($false)
    $start.StandardOutputEncoding = $utf8
    $start.StandardErrorEncoding = $utf8
    $previousInputEncoding = [Console]::InputEncoding
    try {
        [Console]::InputEncoding = $utf8
        $process = [Diagnostics.Process]::Start($start)
    }
    finally {
        [Console]::InputEncoding = $previousInputEncoding
    }
    try {
        $stdout = $process.StandardOutput.ReadToEndAsync()
        $stderr = $process.StandardError.ReadToEndAsync()
        $bytes = [Text.Encoding]::UTF8.GetBytes(($requests -join "`n") + "`n")
        $process.StandardInput.BaseStream.Write($bytes, 0, $bytes.Length)
        $process.StandardInput.Close()
        if (!$process.WaitForExit(15000) -or !$stdout.Wait(3000) -or !$stderr.Wait(3000)) {
            throw 'The bundled server timed out during the MCP handshake.'
        }
        if ($process.ExitCode -ne 0) { throw "The bundled server failed. $($stderr.Result)" }

        $replies = @($stdout.Result.Trim() -split '\r?\n' | ForEach-Object { ConvertFrom-Json -InputObject $_ })
        $initialize = $replies | Where-Object id -eq 1
        $list = $replies | Where-Object id -eq 2
        if ($replies.Count -ne 2 -or $initialize.result.protocolVersion -cne '2025-11-25' -or
            $initialize.result.serverInfo.name -cne 'agent-desktop' -or
            $initialize.result.instructions -cnotlike '*Background-only mode is active.*' -or
            $list.result.tools.name -cnotcontains 'desktop_list_windows') {
            throw 'The bundled server failed MCP initialization or tools/list in strict background mode.'
        }
        [pscustomobject]@{
            Version = $initialize.result.serverInfo.version
            Tools = $list.result.tools.Count
        }
    }
    finally {
        if (!$process.HasExited) {
            $process.Kill()
            [void]$process.WaitForExit(3000)
        }
        $process.Dispose()
    }
}

$root = Split-Path -Parent $PSScriptRoot
$metadata = Join-Path $root 'packaging/desktop'
$binary = Join-Path $root 'bin/agent-desktop.exe'
Assert-WindowsX64 $binary

$output = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)
if (Test-Path -LiteralPath $output) { throw "Choose a new output directory. Already exists: $output" }
$parent = Get-Item -LiteralPath (Split-Path -Parent $output)
if (-not $parent.PSIsContainer) { throw 'The output directory needs an existing parent directory.' }
$stage = Join-Path $parent.FullName ('agent-mcp-mcpb-' + [guid]::NewGuid().ToString('N'))
$files = [IO.Directory]::CreateDirectory((Join-Path $stage 'outputs')).FullName

try {
    $name = "agent-desktop-strict-$Version-windows-x64.mcpb"
    $bundle = Join-Path $files $name
    $manifest = Get-Content -LiteralPath (Join-Path $metadata 'manifest.template.json') -Raw | ConvertFrom-Json
    $manifest.version = $Version
    $manifestPath = Join-Path $stage 'manifest.json'
    [IO.File]::WriteAllText($manifestPath, (($manifest | ConvertTo-Json -Depth 15) + "`n"))

    $entries = [ordered]@{
        'manifest.json' = $manifestPath
        'server/agent-desktop.exe' = $binary
        'LICENSE' = Join-Path $root 'agent-desktop/LICENSE'
        'THIRD_PARTY_NOTICES.md' = Join-Path $root 'THIRD_PARTY_NOTICES.md'
    }
    $zip = [IO.Compression.ZipFile]::Open($bundle, 'Create')
    try {
        foreach ($path in $entries.Keys) {
            $entry = $zip.CreateEntry($path, 'Optimal')
            $entry.LastWriteTime = [DateTimeOffset]::new(2000, 1, 1, 0, 0, 0, [TimeSpan]::Zero)
            $source = [IO.File]::OpenRead($entries[$path])
            try {
                $compressed = $entry.Open()
                try { $source.CopyTo($compressed) }
                finally { $compressed.Dispose() }
            }
            finally { $source.Dispose() }
        }
    }
    finally {
        $zip.Dispose()
    }

    $unpacked = Join-Path $stage 'unpacked bundle'
    [IO.Compression.ZipFile]::ExtractToDirectory($bundle, $unpacked)
    $smokeHome = [IO.Directory]::CreateDirectory((Join-Path $stage 'test home')).FullName
    $smoke = Test-DesktopBundle $unpacked $smokeHome
    $sha = (Get-FileHash -LiteralPath $bundle -Algorithm SHA256).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText((Join-Path $files "$name.sha256"), "$sha  $name`n")

    $registry = Get-Content -LiteralPath (Join-Path $metadata 'server.template.json') -Raw | ConvertFrom-Json
    $registry | Add-Member -NotePropertyMembers @{ title = $manifest.display_name; description = $manifest.description; version = $Version }
    $registry.packages[0] | Add-Member -NotePropertyMembers @{
        identifier = "$($registry.repository.url)/releases/download/$ReleaseTag/$name"
        fileSha256 = $sha
    }
    [IO.File]::WriteAllText((Join-Path $files 'server.json'), (($registry | ConvertTo-Json -Depth 15) + "`n"))
    [IO.Directory]::Move($files, $output)

    [pscustomobject]@{
        Bundle = Join-Path $output $name
        SHA256 = $sha
        RegistryMetadata = Join-Path $output 'server.json'
        ServerVersion = $smoke.Version
        Tools = $smoke.Tools
    }
}
finally {
    $item = Get-Item -LiteralPath $stage -Force
    if ($item.FullName -ine $stage -or $item.Parent.FullName -ine $parent.FullName -or
        $item.Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw 'The staging directory changed identity. Cleanup was refused.'
    }
    Remove-Item -LiteralPath $item.FullName -Recurse -Force
}
