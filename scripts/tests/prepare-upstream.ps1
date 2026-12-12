$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

function Write-Fixture {
    param([string]$Root, [string]$Name, [string]$Value)
    $file = Join-Path $Root $Name
    New-Item -ItemType Directory -Path (Split-Path -Parent $file) -Force | Out-Null
    [IO.File]::WriteAllText($file, $Value.Replace('\n', [string][char]10))
}

function Assert-Equal {
    param($Actual, $Expected, [string]$Description)
    if ($Actual -cne $Expected) {
        throw "$Description - expected '$Expected', got '$Actual'"
    }
}

function Assert-Rejected {
    param([string]$Tag, [string]$Expected)
    $PSNativeCommandUseErrorActionPreference = $false
    $shell = (Get-Process -Id $PID).Path
    $message = (& $shell -NoProfile -File $prepare -Project agent-desktop -Upstream $upstream -Target $Tag 2>&1) -join ' '
    Assert-Equal $LASTEXITCODE 1 'Rejected integration exit code'
    if ($message -notlike "*$Expected*") {
        throw "Expected '$Expected' in rejection, got '$message'"
    }
}

$temp = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$scratch = Join-Path $temp ('agent-mcp-prepare-test-' + [guid]::NewGuid().ToString('N'))
$output = $null
$saved = @{}
foreach ($name in 'TEMP', 'TMP', 'TMPDIR', 'GIT_CONFIG_GLOBAL', 'GIT_CONFIG_NOSYSTEM') {
    $saved[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
}

try {
    $local = Join-Path $scratch 'local repo'
    $upstream = Join-Path $scratch 'upstream repo'
    $results = Join-Path $scratch 'results'
    New-Item -ItemType Directory -Path $local, $upstream, $results | Out-Null
    $env:TEMP = $results
    $env:TMP = $results
    $env:TMPDIR = $results
    $env:GIT_CONFIG_NOSYSTEM = '1'
    $env:GIT_CONFIG_GLOBAL = Join-Path $scratch 'gitconfig'
    [IO.File]::WriteAllText($env:GIT_CONFIG_GLOBAL, '')

    foreach ($root in $local, $upstream) {
        git.exe -C $root init --quiet
        git.exe -C $root config user.name 'Fixture'
        git.exe -C $root config user.email 'fixture@example.invalid'
        git.exe -C $root config core.autocrlf false
    }

    $project = Join-Path $local 'agent-desktop'
    $initial = @{
        'clean.txt' = 'old\n'
        'text-merge.txt' = "first\na\nb\nc\nlast\n"
        'content-conflict.txt' = 'old\n'
        'obsolete.txt' = 'old\n'
        'locally-deleted.txt' = 'old\n'
        'local-only-edit.txt' = 'old\n'
        'pruned/unchanged.txt' = 'old\n'
        'kept/unchanged.txt' = 'old\n'
    }
    foreach ($entry in $initial.GetEnumerator()) {
        Write-Fixture $upstream $entry.Key $entry.Value
        if ($entry.Key -notin 'pruned/unchanged.txt', 'locally-deleted.txt') {
            Write-Fixture $project $entry.Key $entry.Value
        }
    }
    [IO.File]::WriteAllBytes((Join-Path $upstream 'binary.bin'), [byte[]](0, 2, 255))
    [IO.File]::WriteAllBytes((Join-Path $project 'binary.bin'), [byte[]](0, 2, 255))

    git.exe -C $upstream add --all
    git.exe -C $upstream commit --quiet -m 'fixture baseline'
    $baseline = git.exe -C $upstream rev-parse HEAD
    Write-Fixture $local 'THIRD_PARTY_NOTICES.md' ('## agent-desktop\n\n- Snapshot: [v1.0.0](link), ' + [char]96 + $baseline + [char]96 + '\n')
    Write-Fixture $project '.gitignore' 'ignored.txt\n'
    $localScripts = Join-Path $local 'scripts'
    $policyDir = Join-Path $local 'customizations'
    New-Item -ItemType Directory -Path $policyDir | Out-Null
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot '..\..\customizations\windows-only.json') -Destination $policyDir
    New-Item -ItemType Directory -Path $localScripts | Out-Null
    $prepare = Join-Path $localScripts 'prepare-upstream.ps1'
    Copy-Item -LiteralPath (Join-Path (Split-Path -Parent $PSScriptRoot) 'prepare-upstream.ps1') -Destination $prepare
    git.exe -C $local add --all
    git.exe -C $local commit --quiet -m 'fixture import'

    Write-Fixture $project 'text-merge.txt' "local first\na\nb\nc\nlast\n"
    Write-Fixture $project 'content-conflict.txt' 'local\n'
    Write-Fixture $project 'local-only-edit.txt' 'custom\n'
    Write-Fixture $project 'collision.txt' 'untracked customization\n'
    Write-Fixture $project 'ignored.txt' 'ignored secret\n'
    Write-Fixture $upstream 'clean.txt' 'upstream\n'
    Write-Fixture $upstream 'text-merge.txt' "first\na\nb\nc\nupstream last\n"
    Write-Fixture $upstream 'content-conflict.txt' 'upstream\n'
    Write-Fixture $upstream 'locally-deleted.txt' 'upstream\n'
    Write-Fixture $upstream 'collision.txt' 'upstream\n'
    Write-Fixture $upstream 'ignored.txt' 'upstream\n'
    Write-Fixture $upstream 'pruned/new.txt' 'upstream\n'
    Write-Fixture $upstream 'new-dir/new.txt' 'upstream\n'
    Write-Fixture $upstream 'kept/new.txt' 'upstream\n'
    Write-Fixture $upstream 'crates/linux/omitted.rs' 'other platform\n'
    Write-Fixture $upstream '.github/workflows/linux-e2e.yml' 'other runner\n'
    Write-Fixture $project 'crates/macos/kept.rs' 'local work\n'
    Write-Fixture $upstream 'crates/macos/kept.rs' 'upstream work\n'
    [IO.File]::WriteAllBytes((Join-Path $upstream 'binary.bin'), [byte[]](0, 10, 254))
    git.exe -C $upstream rm --quiet obsolete.txt
    git.exe -C $upstream add --all
    git.exe -C $upstream commit --quiet -m 'fixture release'
    git.exe -C $upstream tag -a v1.0.1 -m 'fixture tag'

    $localStatus = (git.exe -C $local status --porcelain) -join '|'
    $upstreamHead = git.exe -C $upstream rev-parse HEAD
    $refs = (git.exe -C $upstream show-ref) -join '|'
    $output = & $prepare -Project agent-desktop -Upstream $upstream -Target v1.0.1
    $manifest = Get-Content -LiteralPath (Join-Path $output 'manifest.json') -Raw | ConvertFrom-Json

    Assert-Equal $manifest.baseline $baseline 'Baseline commit'
    Assert-Equal $manifest.targetCommit $upstreamHead 'Target commit'
    Assert-Equal ($manifest.added.path -join '|') 'kept/new.txt' 'Added files'
    Assert-Equal ($manifest.modified.path -join '|') 'binary.bin|clean.txt|text-merge.txt' 'Modified files'
    Assert-Equal ($manifest.deleted.path -join '|') 'obsolete.txt' 'Deleted files'
    Assert-Equal ($manifest.conflicts.path -join '|') 'collision.txt|content-conflict.txt|crates/macos/kept.rs|ignored.txt|locally-deleted.txt|new-dir/new.txt|pruned/new.txt' 'Files requiring review'
    Assert-Equal ($manifest.excludedPlatforms.path -join '|') '.github/workflows/linux-e2e.yml|crates/linux/omitted.rs' 'Only absent platform trees and files are separated'
    Assert-Equal ([IO.File]::ReadAllText((Join-Path $output 'changes/text-merge.txt'))) ("local first~a~b~c~upstream last~".Replace('~', [string][char]10)) 'Non-overlapping text merge'
    Assert-Equal ([BitConverter]::ToString([IO.File]::ReadAllBytes((Join-Path $output 'changes/binary.bin'))).Replace('-', '')) '000AFE' 'Binary bytes'
    Assert-Equal (Test-Path -LiteralPath (Join-Path $output 'conflicts/merged/content-conflict.txt')) $true 'Text conflict markers'
    Assert-Equal (Test-Path -LiteralPath (Join-Path $output 'conflicts/local/ignored.txt')) $false 'Ignored source stays unread'
    Assert-Equal ((git.exe -C $local status --porcelain) -join '|') $localStatus 'Local worktree status'
    Assert-Equal (git.exe -C $upstream rev-parse HEAD) $upstreamHead 'Upstream worktree HEAD'
    Assert-Equal ((git.exe -C $upstream show-ref) -join '|') $refs 'Upstream refs'
    Assert-Equal ((git.exe -C $upstream status --porcelain) -join '|') '' 'Upstream worktree status'

    Assert-Rejected 'v1.0.1-beta' 'Target must be a stable version tag'
    $env:TEMP = $local
    $env:TMP = $local
    Assert-Rejected 'v1.0.1' 'temporary directory must be outside both worktrees'
    Assert-Equal (@(Get-ChildItem -LiteralPath $local -Filter 'agent-mcp-upstream-*').Count) 0 'No output inside the worktree'
    $env:TEMP = $results
    $env:TMP = $results

    git.exe -C $upstream mv clean.txt case-rename.tmp
    git.exe -C $upstream mv case-rename.tmp CLEAN.txt
    git.exe -C $upstream commit --quiet -m 'fixture case alias'
    git.exe -C $upstream tag v1.0.2
    Assert-Rejected 'v1.0.2' 'Windows case collision'
    'prepare-upstream fixture passed'
} finally {
    foreach ($name in $saved.Keys) {
        [Environment]::SetEnvironmentVariable($name, $saved[$name], 'Process')
    }
    $resolved = Resolve-Path -LiteralPath $scratch -ErrorAction SilentlyContinue
    $prefix = $temp.TrimEnd('\', '/') + [IO.Path]::DirectorySeparatorChar + 'agent-mcp-prepare-test-'
    if ($resolved -and $resolved.ProviderPath -ceq $scratch -and
        $resolved.ProviderPath.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) {
        Remove-Item -LiteralPath $resolved.ProviderPath -Recurse -Force
    }
}
