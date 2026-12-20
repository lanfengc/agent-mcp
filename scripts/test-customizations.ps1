[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [ValidateSet('agent-desktop', 'agent-browser')]
    [string]$Project,

    [Parameter(Mandatory = $true)]
    [string]$Executable,
    [string]$BrowserPath,
    [switch]$HeadedBrowser,
    [switch]$DesktopWindow
)

$ErrorActionPreference = 'Stop'
if ($Executable -notmatch '^(?:[A-Za-z]:[\\/]|\\\\[^\\]+\\[^\\]+\\)') {
    throw 'Executable must be an absolute Windows path.'
}
$binaryItem = Get-Item -LiteralPath $Executable
if ($binaryItem.PSIsContainer -or $binaryItem.Extension -ine '.exe') {
    throw 'Executable must be an existing .exe file.'
}
$binary = $binaryItem.FullName
$repoRoot = Split-Path -Parent $PSScriptRoot
$manifest = if ($Project -eq 'agent-desktop') {
    Join-Path $repoRoot 'agent-desktop\Cargo.toml'
}
else {
    Join-Path $repoRoot 'agent-browser\cli\Cargo.toml'
}
$version = [regex]::Match([IO.File]::ReadAllText($manifest), '(?m)^version\s*=\s*"([^"]+)"')
if (-not $version.Success) {
    throw "Could not read the version from $manifest."
}

$tempRoot = (Get-Item -LiteralPath ([IO.Path]::GetTempPath())).FullName.TrimEnd([char[]]@('\', '/'))
$runId = [guid]::NewGuid().ToString('N')
$scratch = Join-Path $tempRoot "agent-mcp-smoke-$runId"
$utf8 = New-Object System.Text.UTF8Encoding($false)

function Assert-Smoke {
    param([bool]$Condition, [string]$Description)
    if (-not $Condition) {
        throw "Smoke check failed: $Description"
    }
}

function Invoke-IsolatedProcess {
    param([string[]]$Arguments, [string]$Stdin)

    $start = New-Object System.Diagnostics.ProcessStartInfo
    $start.FileName = $binary
    # The suite uses simple argv tokens. JSON is delivered separately on stdin.
    foreach ($argument in $Arguments) {
        if ($argument -notmatch '^[A-Za-z0-9_,.\-:]+$') {
            throw 'Unexpected character in a smoke-test argument.'
        }
    }
    $start.Arguments = $Arguments -join ' '
    Write-Verbose "$Project $($start.Arguments)"
    $start.WorkingDirectory = $workDirectory
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardInput = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $start.StandardOutputEncoding = $utf8
    $start.StandardErrorEncoding = $utf8
    $start.EnvironmentVariables.Clear()
    foreach ($key in $childEnvironment.Keys) {
        $start.EnvironmentVariables[$key] = $childEnvironment[$key]
    }

    $process = New-Object System.Diagnostics.Process
    $process.StartInfo = $start
    $started = $false
    try {
        # .NET Framework uses Console.InputEncoding for the child's stdin
        # writer. A UTF-8 preamble would corrupt the first MCP request.
        $previousInputEncoding = [Console]::InputEncoding
        try {
            [Console]::InputEncoding = $utf8
            $started = $process.Start()
        }
        finally {
            [Console]::InputEncoding = $previousInputEncoding
        }
        if (-not $started) {
            throw "Could not start $Project."
        }
        $rpc = $Arguments[0] -eq 'mcp'
        if (!$rpc) { $stdout = $process.StandardOutput.ReadToEndAsync() }
        $stderr = $process.StandardError.ReadToEndAsync()
        if ($Stdin) {
            $bytes = $utf8.GetBytes($Stdin)
            $process.StandardInput.BaseStream.Write($bytes, 0, $bytes.Length)
            $process.StandardInput.BaseStream.Flush()
        }
        $process.StandardInput.Close()
        if ($rpc) {
            # The server sends one line per request. A persistent browser
            # descendant can keep an inherited pipe open after both replies.
            $replies = foreach ($id in 1, 2) {
                $line = $process.StandardOutput.ReadLineAsync()
                if (!$line.Wait(45000) -or !$line.Result) { throw "Missing MCP response $id" }
                $line.Result
            }
        }
        if (-not $process.WaitForExit(30000)) {
            throw "$Project $($Arguments -join ' ') timed out."
        }
        if (!$rpc -and (!$stdout.Wait(10000) -or !$stderr.Wait(10000))) {
            throw "$Project $($start.Arguments) left a redirected output pipe open."
        }
        [pscustomobject]@{
            ExitCode = $process.ExitCode
            Stdout = if ($rpc) { $replies -join [char]10 } else { $stdout.Result }
            Stderr = if ($stderr.IsCompleted) { $stderr.Result } else { '' }
        }
    }
    finally {
        if ($started -and -not $process.HasExited) {
            $process.Kill()
            [void]$process.WaitForExit(3000)
        }
        $process.Dispose()
    }
}

function Assert-Help {
    param([string]$Command, [string[]]$Contains)
    $run = Invoke-IsolatedProcess -Arguments @($Command, '--help')
    Assert-Smoke ($run.ExitCode -eq 0) "$Project $Command --help exits successfully"
    foreach ($literal in $Contains) {
        Assert-Smoke ($run.Stdout.Contains($literal)) "$Project $Command --help includes $literal"
    }
}

function Convert-SmokeJson {
    param([string]$Text, [string]$Context)
    try {
        ConvertFrom-Json -InputObject $Text -ErrorAction Stop
    }
    catch {
        throw "$Context did not return JSON."
    }
}

function Invoke-BrowserCommand {
    param([string[]]$Arguments, [string]$Stdin, [switch]$ExpectFailure)
    $run = Invoke-IsolatedProcess -Arguments (@('--json') + $Arguments) -Stdin $Stdin
    $response = Convert-SmokeJson $run.Stdout ($Arguments -join ' ')
    if ($ExpectFailure) {
        Assert-Smoke ($run.ExitCode -ne 0 -and $response.success -eq $false) "$($Arguments -join ' ') returns a failure"
    }
    else {
        Assert-Smoke ($run.ExitCode -eq 0 -and $response.success -eq $true) "$($Arguments -join ' ') succeeds"
    }
    $response
}

function Invoke-McpRequest {
    param([string]$Method, [hashtable]$Params, [switch]$DesktopCore)
    $initialize = @{
        jsonrpc = '2.0'; id = 1; method = 'initialize'
        params = @{
            protocolVersion = '2025-11-25'; capabilities = @{}
            clientInfo = @{ name = 'customizations-smoke'; version = '1' }
        }
    }
    $initialized = @{ jsonrpc = '2.0'; method = 'notifications/initialized' }
    $request = @{ jsonrpc = '2.0'; id = 2; method = $Method; params = $Params }
    $lines = @($initialize, $initialized, $request) | ForEach-Object {
        ConvertTo-Json -InputObject $_ -Compress -Depth 20
    }
    $serverArgs = @('mcp')
    if ($Project -eq 'agent-browser') { $serverArgs += @('--tools', 'core,tabs') }
    elseif ($DesktopCore) { $serverArgs += @('--tools', 'core') }
    $run = Invoke-IsolatedProcess -Arguments $serverArgs -Stdin (($lines -join [char]10) + [char]10)
    Assert-Smoke ($run.ExitCode -eq 0) 'MCP server exits successfully on stdin EOF'
    $replies = @($run.Stdout -split '\r?\n' | Where-Object { $_ } | ForEach-Object {
        Convert-SmokeJson $_ "MCP $Method"
    })
    $init = @($replies | Where-Object { $_.id -eq 1 })
    $reply = @($replies | Where-Object { $_.id -eq 2 })
    Assert-Smoke ($init.Count -eq 1 -and $init[0].result.protocolVersion -eq '2025-11-25') ("MCP initialize succeeds. Reply IDs: $($replies.id -join ','); $($replies[0].error.message)")
    Assert-Smoke ($reply.Count -eq 1) "MCP $Method returns a single response"
    Assert-Smoke ($null -eq $reply[0].error) "MCP $Method returns a tool result"
    $reply[0].result
}

function Invoke-WorkspaceTool {
    param([string]$Name, [hashtable]$Arguments, [switch]$ExpectFailure)
    $result = Invoke-McpRequest -Method 'tools/call' -Params @{ name = $Name; arguments = $Arguments }
    $response = $result.structuredContent.response
    if ($ExpectFailure) {
        Assert-Smoke ($result.isError -eq $true -and $response.success -eq $false) "MCP $Name returns a failure"
    }
    else {
        if ($result.isError -or $response.success -ne $true) {
            throw "MCP $Name failed. $($result.content[0].text)"
        }
    }
    $response
}

function Assert-NoDaemonStarted {
    $files = @(Get-ChildItem -LiteralPath $socketDirectory -Recurse -File | Where-Object {
        $_.Extension -in '.pid', '.port', '.lock'
    })
    Assert-Smoke ($files.Count -eq 0) 'rejected browser work did not start a daemon'
}

function Test-DesktopCustomization {
    Assert-Help 'snapshot' @('--observe', '--window-id')
    Assert-Help 'batch' @('--target-window', '--stop-on-error')
    $full = Invoke-McpRequest 'tools/list' @{}
    $core = Invoke-McpRequest 'tools/list' @{} -DesktopCore
    $names = @($core.tools.name)
    foreach ($tool in @('desktop_list_windows', 'desktop_observe', 'desktop_act', 'desktop_wait', 'desktop_restore', 'desktop_skills_get')) {
        Assert-Smoke ($names -contains $tool -and $full.tools.name -contains $tool) "both desktop profiles expose $tool"
    }
    Assert-Smoke ($names.Count -eq 6 -and $full.tools.name -contains 'desktop_batch') 'core stays small and all keeps batch'
    $invalid = @{window_id = 'w-1'; steps = @(
        @{command='press';args=@{combo='enter'}},
        @{command='press';args=@{window_id='w-2';combo='enter'}}
    )}
    $rejected = Invoke-McpRequest 'tools/call' @{name='desktop_act';arguments=$invalid} -DesktopCore
    Assert-Smoke ($rejected.isError -and $rejected.content[0].text -match 'different window') 'scoped actions reject cross-window steps before dispatch'
    Assert-Help 'press' @('--text', '--receiver-hwnd', '--background', '--window-id')
    Assert-Help 'mouse-click' @('--xy', '--window-xy', '--client', '--capture-id', '--background', '--restore-minimized', '--cursor-fallback', '--semantic')
    Assert-Help 'mouse-move' @('--window-id', '--capture-id', '--client')
    Assert-Help 'mouse-wheel' @('--window-id', '--capture-id', '--client')
    Assert-Help 'hover' @('--window-id', '--capture-id', '--duration')
    Assert-Help 'drag' @('--window-id', '--capture-id', '--client')
    Assert-Help 'screenshot' @('--window-id', '--ocr', '--ocr-language', '--ocr-query')
    Assert-Help 'hover-click' @('--window-id', '--anchor', '--item', '--away', '--template-png')
    Assert-Help 'menu-select' @('--window-id', '--anchor', '--item', '--away', '--link-name')

    $childEnvironment.AGENT_DESKTOP_READ_ONLY = '0'
    $childEnvironment.AGENT_DESKTOP_BACKGROUND_ONLY = '1'
    $run = Invoke-IsolatedProcess -Arguments @('--headed', 'version')
    $reply = Convert-SmokeJson $run.Stdout 'desktop headed conflict'
    Assert-Smoke ($run.ExitCode -eq 1 -and $reply.error.code -eq 'POLICY_DENIED') 'strict mode rejects headed calls'
    $versionReply = Invoke-McpRequest 'tools/call' @{ name = 'desktop_version'; arguments = @{} }
    Assert-Smoke ($versionReply.structuredContent.ok -eq $true) 'strict mode allows observation'
    $batch = '[{"command":"version"},{"command":"press","args":{"window_id":"w-0","combo":"ctrl+c"}}]'
    $result = Invoke-McpRequest 'tools/call' @{ name = 'desktop_batch'; arguments = @{ commands_json = $batch } }
    $failure = $result.structuredContent.error
    Assert-Smoke ($result.isError -and $failure.code -eq 'POLICY_DENIED' -and
        $failure.details.batch_index -eq 1 -and $failure.disposition.delivery -eq 'not_delivered') 'MCP checks the whole batch before dispatch'
    $batch = '[{"command":"restore","args":{"window_id":"w-0"}},{"command":"press","args":{"window_id":"w-0","text":"unpinned"}}]'
    $result = Invoke-McpRequest 'tools/call' @{ name = 'desktop_batch'; arguments = @{ commands_json = $batch } }
    $failure = $result.structuredContent.error
    Assert-Smoke ($result.isError -and $failure.code -eq 'POLICY_DENIED' -and
        $failure.details.batch_index -eq 1 -and $failure.disposition.delivery -eq 'not_delivered') 'strict mode admits an explicit restore and requires a pinned text receiver'
}

function Test-DesktopWindow {
    $fixture = Join-Path $PSScriptRoot 'fixtures\desktop-window.ps1'
    $process = Start-Process powershell.exe -WindowStyle Hidden -PassThru -ArgumentList @(
        '-NoProfile', '-NonInteractive', '-STA', '-File', ('"' + $fixture + '"'), ('"' + $scratch + '"')
    ) -RedirectStandardError (Join-Path $scratch 'fixture.log')
    try {
        $ready = Join-Path $scratch 'ready'
        $deadline = [DateTime]::UtcNow.AddSeconds(60)
        while (!(Test-Path -LiteralPath $ready) -and !$process.HasExited -and [DateTime]::UtcNow -lt $deadline) {
            Start-Sleep -Milliseconds 100
        }
        Assert-Smoke (Test-Path -LiteralPath $ready) 'off-screen window starts'
        $list = Invoke-McpRequest 'tools/call' @{name='desktop_list_windows'; arguments=@{}} -DesktopCore
        $matchesById = @($list.structuredContent.data | Where-Object {
            $_.pid -eq $process.Id -and $_.title -eq "agent-mcp-$($process.Id)"
        })
        Assert-Smoke ($matchesById.Count -eq 1 -and !$matchesById[0].is_focused) 'unique background fixture'
        $window = $matchesById[0].id
        $request = @{name='desktop_observe'; arguments=@{window_id=$window}}
        $read = Invoke-McpRequest 'tools/call' $request -DesktopCore
        $data = $read.structuredContent.data
        Assert-Smoke ($data.source -eq 'tree' -and $data.window.id -eq $window) 'auto reads the exact window'
        $field = @($data.tree.children | Where-Object { $_.name -eq 'Draft' })
        $button = @($data.tree.children | Where-Object { $_.name -eq 'Save' })
        Assert-Smoke ($field.Count -eq 1 -and $button.Count -eq 1) 'form controls have unique targets'
        $steps = @(
            @{command='set-value'; args=@{ref_id=$field[0].ref_id; value=$runId}},
            @{command='wait'; args=@{element=$field[0].ref_id; predicate='value'; value=$runId; timeout=3000}},
            @{command='click'; args=@{ref_id=$button[0].ref_id}},
            @{command='wait'; args=@{text='Saved locally'; timeout=3000}}
        )
        $plan = @{name='desktop_act'; arguments=@{window_id=$window; steps=$steps}}
        $reply = Invoke-McpRequest 'tools/call' $plan -DesktopCore
        if ($reply.isError) { throw "Fixture plan failed. $($reply.content[0].text)" }
        $summary = $reply.structuredContent.data.summary
        Assert-Smoke ($summary.satisfied_waits -eq 2 -and $summary.successful_steps -eq 4) 'waits prove their own conditions'
        Assert-Smoke ([IO.File]::ReadAllText((Join-Path $scratch 'saved')) -ceq $runId) 'the fixture saved the supplied text'
        $request.arguments.mode = 'image'
        $picture = Invoke-McpRequest 'tools/call' $request -DesktopCore
        $capture = $picture.structuredContent.data
        Assert-Smoke ($capture.capture_id -and $capture.window.id -eq $window -and $capture.capture_backend -and
            $picture.content[1].type -eq 'image' -and !$capture.data) 'MCP image and matching capture metadata'
        $count = Join-Path $scratch 'count'
        $minimized = Join-Path $scratch 'minimized'
        [IO.File]::WriteAllText((Join-Path $scratch 'minimize'), 'once')
        $deadline = [DateTime]::UtcNow.AddSeconds(5)
        while (!(Test-Path -LiteralPath $minimized) -and [DateTime]::UtcNow -lt $deadline) {
            Start-Sleep -Milliseconds 50
        }
        Assert-Smoke (Test-Path -LiteralPath $minimized) 'fixture accepted minimization'
        $click = @('mouse-click', '--window-id', $window, '--xy', '60,120', '--client')
        $blocked = Invoke-IsolatedProcess -Arguments $click
        $refusal = Convert-SmokeJson $blocked.Stdout 'strict minimized click'
        $list = Invoke-McpRequest 'tools/call' @{name='desktop_list_windows'; arguments=@{}} -DesktopCore
        $same = @($list.structuredContent.data | Where-Object { $_.id -eq $window -and $_.pid -eq $process.Id })
        Assert-Smoke ($same.Count -eq 1 -and $same[0].minimized -and !$refusal.ok -and
            $refusal.error.disposition.delivery -eq 'not_delivered' -and
            [IO.File]::ReadAllText($count) -eq '1') 'strict input leaves the window minimized and delivers nothing'
        $childEnvironment.Remove('AGENT_DESKTOP_BACKGROUND_ONLY')
        $again = @{name='desktop_act'; arguments=@{window_id=$window; steps=@($steps[2])}}
        $reply = Invoke-McpRequest 'tools/call' $again -DesktopCore
        if ($reply.isError) { throw "Ordinary minimized click failed. $($reply.content[0].text)" }
        $list = Invoke-McpRequest 'tools/call' @{name='desktop_list_windows'; arguments=@{}} -DesktopCore
        $same = @($list.structuredContent.data | Where-Object { $_.id -eq $window -and $_.pid -eq $process.Id })
        Assert-Smoke ($same.Count -eq 1 -and $same[0].minimized -eq $false -and
            [IO.File]::ReadAllText($count) -eq '2') 'ordinary input restores the same window and clicks exactly once'
        Assert-Smoke (!(Test-Path -LiteralPath (Join-Path $scratch 'activated'))) 'the fixture never took focus'
    }
    finally {
        [IO.File]::WriteAllText((Join-Path $scratch 'stop'), 'close')
        if (!$process.WaitForExit(10000)) { $process.Kill(); $process.WaitForExit() }
        $process.Dispose()
    }
}

function Test-LocalWorkflows {
    $childEnvironment.AGENT_BROWSER_EXECUTABLE_PATH = (Get-Item -LiteralPath $BrowserPath).FullName
    $childEnvironment.AGENT_BROWSER_IDLE_TIMEOUT_MS = '60000'
    $childEnvironment.AGENT_BROWSER_HEADED = if ($HeadedBrowser) { 'true' } else { 'false' }
    $childEnvironment.Remove('AGENT_BROWSER_EPHEMERAL_PROFILE')
    $first = 'check--one'
    $other = 'check-two'
    $registered = @()
    try {
        foreach ($name in $first, $other) {
            $result = Invoke-BrowserCommand @('--session', $name, 'workspace', 'create')
            $registered += $name
            Assert-Smoke ($result.data.session -ceq $name) 'registration preserves the original daemon name'
        }
        $before = Invoke-BrowserCommand @('--session', $first, 'tab', 'list')
        Assert-Smoke (@($before.data.tabs).Count -eq 0 -and $before.data.lifecycle.launched -eq $false -and
            $before.data.lifecycle.reused -eq $false) 'listing tabs leaves a cold browser stopped'
        $created = Invoke-BrowserCommand @('--session', $first, 'tab', 'new', '--background', 'about:blank')
        $listed = Invoke-BrowserCommand @('--session', $first, 'tab', 'list')
        Assert-Smoke (@($listed.data.tabs).Count -eq 1 -and $created.data.total -eq 1) 'the first tab reuses the owned startup page'
        Assert-Smoke ($listed.data.lifecycle.launched -eq $false -and $listed.data.lifecycle.reused -eq $true) 'listing tabs reports a live browser as reused'
        $next = Invoke-WorkspaceTool 'agent_browser_tab_new' @{ session=$first; background=$true; url='about:blank' }
        $listed = Invoke-BrowserCommand @('--session', $first, 'tab', 'list')
        Assert-Smoke (@($listed.data.tabs).Count -eq 2 -and $next.data.tabId -ne $created.data.tabId) 'an existing blank tab remains untouched'
        $setup = "document.title='First'; document.body.innerHTML='<button id=check>Check</button>'; document.querySelector('button').onclick=e=>{e.target.innerText='Verified'; document.title='Done'}; true"
        $payload = ConvertTo-Json -Compress -InputObject @('eval', $setup)
        $before = Invoke-BrowserCommand @('--session', $first, 'fast-act', '--full') -Stdin $payload
        Assert-Smoke ($before.data.observation.snapshot.tree -match 'Check') 'interactive snapshot contains a test button'
        # Windows shell integration runs after startup. A relaunched browser can
        # answer commands successfully while losing the original page.
        Start-Sleep -Seconds 12
        $live = Invoke-BrowserCommand @('--session', $first, 'get', 'title')
        Assert-Smoke ($live.data.lifecycle.launched -eq $false -and $live.data.lifecycle.reused -eq $true -and
            $live.data.title -ceq 'First') 'the same browser and page survive delayed startup tasks'
        $click = Invoke-WorkspaceTool 'agent_browser_fast_act' @{session=$first;command=@('click', '#check');full=$true}
        Assert-Smoke ($click.data.observation.snapshot.tree -match 'Verified') 'one click returns the updated page'
        $delta = Invoke-WorkspaceTool 'agent_browser_fast_observe' @{session=$first}
        Assert-Smoke ($delta.data.snapshot.kind -eq 'unchanged') 'unchanged snapshot omits the full tree'
        $observed = Invoke-BrowserCommand @('--session', $first, '--observe', 'click', 'button')
        Assert-Smoke ($observed.data.observation -and !$observed.data.observation.error -and !$observed.data.observation.skipped) 'upstream observation works after local fast-act'
        $plan = @{ jobs = @(
            @{session=$first; steps=@(
                @{command=@('get','title')},
                @{if=@{pointer='/title';equals='Done'};then=@(@{repeat=2;steps=@(@{command=@('get','text','#check')})})}
            )},
            @{session=$other; steps=@(@{command=@('open','about:blank')}, @{command=@('get','title')})}
        )}
        $jobs = (Invoke-WorkspaceTool 'agent_browser_workflow_run' $plan).data.jobs
        Assert-Smoke ($jobs.Count -eq 2 -and $jobs[0].session -eq $first -and $jobs[1].session -eq $other) 'parallel jobs keep input order'
        Assert-Smoke ($jobs[0].steps.Count -eq 3 -and $jobs[0].steps[2].data.text -eq 'Verified') 'conditional repeat reads the updated button twice'
        Assert-Smoke ($jobs[1].steps[1].data.title -ne 'Done') 'other session has an independent tab'
        $null = Invoke-WorkspaceTool 'agent_browser_handoff' @{session=$first}
        $null = Invoke-BrowserCommand @('--session', $first, 'fast-observe') -ExpectFailure
        $null = Invoke-BrowserCommand @('--session', $other, 'get', 'title')
        $null = Invoke-WorkspaceTool 'agent_browser_resume' @{session=$first}
        $response = Invoke-BrowserCommand @('--session', $first, 'get', 'title')
        Assert-Smoke ($response.data.title -eq 'Done') 'resuming preserves the page'
    }
    finally {
        foreach ($name in $registered) {
            $null = Invoke-BrowserCommand @('--session', $name, 'workspace', 'resume')
            $null = Invoke-BrowserCommand @('--session', $name, 'workspace', 'close')
        }
    }
    $profiles = @(Get-ChildItem -LiteralPath $childEnvironment.HOME -Directory -Recurse -Force |
        Where-Object { $_.Parent.Name -eq 'profiles' } | ForEach-Object { $_.Name })
    Assert-Smoke ($profiles -contains 'check-one' -and $profiles -contains $other) 'workspace close retains distinct persistent profiles'

    foreach ($title in 'First', 'Second', 'Third') {
        try {
            $url = "data:text/html,%3Ctitle%3E$title%3C/title%3E"
            $null = Invoke-WorkspaceTool 'agent_browser_tab_new' @{ session='check-reopen'; background=$true; url=$url }
            $listed = Invoke-BrowserCommand @('--session', 'check-reopen', 'tab', 'list')
            $leftovers = @($listed.data.tabs | Where-Object {
                $_.url -eq 'about:blank' -or $_.url -like 'data:text/plain,agent-browser-*'
            })
            $observed = $listed.data.tabs | Select-Object title, url | ConvertTo-Json -Compress
            Assert-Smoke ($leftovers.Count -eq 0 -and $listed.data.tabs.title -contains $title) "reopening a persistent profile for $title leaves no extra startup tab. Observed $observed"
        }
        finally {
            $null = Invoke-BrowserCommand @('--session', 'check-reopen', 'close')
        }
    }

    $policy = Join-Path $scratch 'confirm-close.json'
    [IO.File]::WriteAllText($policy, '{"confirm":["close"]}', $utf8)
    $childEnvironment.AGENT_BROWSER_ACTION_POLICY = $policy
    $childEnvironment.AGENT_BROWSER_IDLE_TIMEOUT_MS = '10000'
    $null = Invoke-BrowserCommand @('--session', 'review', 'workspace', 'create')
    $null = Invoke-BrowserCommand @('--session', 'review', 'open', 'about:blank')
    $request = Invoke-BrowserCommand @('--session', 'review', 'workspace', 'close')
    Assert-Smoke ($request.data.confirmation_required -eq $true) 'the session policy still controls workspace close'
    $null = Invoke-BrowserCommand @('--session', 'review', 'workspace', 'switch')
    $reply = Invoke-BrowserCommand @('--session', 'review', 'confirm', $request.data.confirmation_id)
    Assert-Smoke ($reply.data.workspaceClosed -eq $true) 'a confirmed close unregisters the workspace'
    $listed = Invoke-BrowserCommand @('workspace', 'list')
    Assert-Smoke (@($listed.data.workspaces).Count -eq 0) 'confirmed close leaves no stale registration'
    Write-Host 'Local Chromium workflow checks passed.'
}

function Test-BrowserCustomization {
    Assert-Help 'open' @('open [url]', 'about:blank')
    Assert-Help 'tab' @('--background')
    Assert-Help 'wait' @('--download', '--timeout')
    Assert-Help 'workspace' @('workspace list', 'handoff', 'resume')
    Assert-Help 'workflow' @('workflow run')
    Assert-Help 'fast-observe' @('fast-observe', '--full')
    Assert-Help 'fast-act' @('fast-act', '--full')

    $tools = @()
    $params = @{}
    $hasBackgroundTab = $false
    $hasObserve = $false
    for ($page = 0; $page -lt 8; $page++) {
        $result = Invoke-McpRequest -Method 'tools/list' -Params $params
        $tools += @($result.tools | ForEach-Object { $_.name })
        foreach ($tool in $result.tools) {
            if ($tool.name -eq 'agent_browser_click') {
                $hasObserve = $tool.inputSchema.properties.observe.type -eq 'boolean'
            }
            if ($tool.name -eq 'agent_browser_tab_new') {
                $hasBackgroundTab = $tool.inputSchema.properties.background.type -eq 'boolean'
            }
        }
        if (-not $result.nextCursor) {
            break
        }
        $params = @{ cursor = $result.nextCursor }
    }
    foreach ($name in @(
        'open', 'snapshot', 'tab_list', 'batch',
        'workspace_create', 'workspace_list', 'workspace_switch', 'workspace_close',
        'handoff', 'resume', 'fast_observe', 'fast_act', 'workflow_run'
    )) {
        Assert-Smoke ($tools -contains "agent_browser_$name") "core,tabs MCP lists agent_browser_$name"
    }

    Assert-Smoke $hasBackgroundTab 'MCP supports background tab creation'
    Assert-Smoke $hasObserve 'MCP exposes upstream post-action observation'
    $session = 'smoke-workspace'
    $sessionArg = @{ session = $session }
    $registered = Invoke-BrowserCommand @('--session', $session, 'workspace', 'create')
    Assert-Smoke ($registered.data.session -eq $session -and $registered.data.paused -eq $false) 'CLI registers an active workspace'
    $selected = Invoke-WorkspaceTool -Name 'agent_browser_workspace_switch' -Arguments $sessionArg
    Assert-Smoke ($selected.data.session -eq $session -and $selected.data.paused -eq $false) 'MCP selects the same workspace'
    $handoff = Invoke-WorkspaceTool -Name 'agent_browser_handoff' -Arguments $sessionArg
    Assert-Smoke ($handoff.data.paused -eq $true) 'MCP hands the workspace off'
    $refused = Invoke-BrowserCommand -Arguments @('--session', $session, 'open', 'about:blank') -ExpectFailure
    Assert-Smoke ($refused.error -match 'handed off') 'CLI open respects handoff'
    $refused = Invoke-WorkspaceTool -Name 'agent_browser_open' -Arguments @{ session = $session; url = 'about:blank' } -ExpectFailure
    Assert-Smoke ($refused.error -match 'handed off') 'MCP open respects handoff'
    $resumed = Invoke-BrowserCommand @('--session', $session, 'workspace', 'resume')
    Assert-Smoke ($resumed.data.paused -eq $false) 'CLI resumes the workspace'

    $invalid = '{"steps":[{"command":["open","about:blank"]},{"command":["close"]}]}'
    $refused = Invoke-BrowserCommand -Arguments @('--session', $session, 'workflow', 'run') -Stdin $invalid -ExpectFailure
    Assert-Smoke ($refused.error -match '/steps/1') 'workflow rejects all steps before dispatching the first command'
    $refused = Invoke-BrowserCommand -Arguments @('--session', $session, 'fast-act') -Stdin '["close"]' -ExpectFailure
    Assert-Smoke ($refused.error -match 'allowlist') 'fast-act refuses browser lifecycle commands'
    Assert-NoDaemonStarted

    $null = Invoke-WorkspaceTool -Name 'agent_browser_workspace_close' -Arguments $sessionArg
    $listed = Invoke-BrowserCommand @('workspace', 'list')
    Assert-Smoke (@($listed.data.workspaces).Count -eq 0) 'MCP close unregisters the workspace'
}

New-Item -ItemType Directory -Path $scratch | Out-Null
try {
    $workDirectory = Join-Path $scratch 'work'
    $socketDirectory = Join-Path $scratch 'socket'
    $configPath = Join-Path $scratch 'agent-browser.json'
    $windows = $env:SystemRoot
    $childEnvironment = @{
        SystemRoot = $windows
        WINDIR = $windows
        ComSpec = Join-Path $windows 'System32\cmd.exe'
        PATH = (Join-Path $windows 'System32') + ';' + $windows
        HOME = Join-Path $scratch 'home'
        USERPROFILE = Join-Path $scratch 'home'
        # SHGetFolderPath also resolves these from USERPROFILE. Unrelated
        # scratch paths cause delayed taskbar shortcut migration to fail.
        APPDATA = Join-Path $scratch 'home\AppData\Roaming'
        LOCALAPPDATA = Join-Path $scratch 'home\AppData\Local'
        TEMP = Join-Path $scratch 'temp'
        TMP = Join-Path $scratch 'temp'
        NO_COLOR = '1'
        AGENT_DESKTOP_HOME = Join-Path $scratch 'desktop'
        AGENT_DESKTOP_READ_ONLY = '1'
        AGENT_BROWSER_CONFIG = $configPath
        AGENT_BROWSER_SOCKET_DIR = $socketDirectory
        AGENT_BROWSER_NAMESPACE = "smoke-$runId"
        AGENT_BROWSER_ENGINE = 'chrome'
        AGENT_BROWSER_EPHEMERAL_PROFILE = '1'
        AGENT_BROWSER_EXECUTABLE_PATH = Join-Path $scratch 'browser-must-not-launch.exe'
        AGENT_BROWSER_IDLE_TIMEOUT_MS = '2000'
    }
    foreach ($directory in @($workDirectory, $socketDirectory, $childEnvironment.HOME, $childEnvironment.APPDATA,
        $childEnvironment.LOCALAPPDATA, $childEnvironment.TEMP, $childEnvironment.AGENT_DESKTOP_HOME)) {
        New-Item -ItemType Directory -Path $directory | Out-Null
    }
    [IO.File]::WriteAllText($configPath, '{}', $utf8)

    $actual = Invoke-IsolatedProcess -Arguments @('--version')
    $expectedVersion = "$Project $($version.Groups[1].Value)"
    Assert-Smoke ($actual.ExitCode -eq 0 -and $actual.Stdout.Trim() -eq $expectedVersion) "version equals $expectedVersion"
    if ($Project -eq 'agent-desktop') {
        Test-DesktopCustomization
        if ($DesktopWindow) { Test-DesktopWindow }
    }
    else {
        Test-BrowserCustomization
        if ($BrowserPath) { Test-LocalWorkflows }
    }
    Write-Host "$Project customization checks passed."
}
finally {
    $item = Get-Item -LiteralPath $scratch -Force
    if ($item.FullName -ine $scratch -or $item.Parent.FullName.TrimEnd([char[]]@('\', '/')) -ine $tempRoot -or
        $item.Name -cne "agent-mcp-smoke-$runId" -or
        ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'The scratch directory changed identity. Cleanup was refused.'
    }
    Remove-Item -LiteralPath $item.FullName -Recurse -Force
}
