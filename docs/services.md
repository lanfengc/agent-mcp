# Windows setup · 按需配置

[中文首页](../README.md) · [English](../README.en.md) · [完整中文配置](windows.md) · [Compatibility](compatibility.md#results)

## Verify

从同一 [Release](https://github.com/lanfengc/agent-mcp/releases/latest) 下载所选文件和同名的 `.sha256`，放在同一目录。在该目录运行以下命令，按提示输入 ZIP 或 MCPB 的文件名。校验不匹配时停止安装。当前 Windows 程序未做 Authenticode 签名。

Download the package and its matching `.sha256` from the same release. Run this in the download directory and enter the ZIP or MCPB filename. The check compares bytes with the published digest. The Windows executables are unsigned.

```powershell
$file = Read-Host 'Package filename'
$expected = ((Get-Content -LiteralPath "$file.sha256" -Raw -ErrorAction Stop).Trim() -split '\s+')[0]
$actual = (Get-FileHash -LiteralPath $file -Algorithm SHA256 -ErrorAction Stop).Hash
if ($expected -notmatch '^[0-9a-f]{64}$' -or $actual -ne $expected) { throw 'SHA-256 mismatch' }
'SHA-256 OK'
```

## Desktop

从首页的命令、扩展和以下手动配置中选一种。合并时保留其他服务和环境变量，将 `C:\Tools\agent-mcp` 换为解压路径。重启服务后，先用空白记事本试用。

Choose the CLI commands on the home page, the extension or the manual setup below. Merge just the settings you need, preserve existing entries, replace the sample path and start a new session.

**Codex** · `%USERPROFILE%\.codex\config.toml` · [MCP documentation](https://developers.openai.com/codex/mcp)

```toml
[mcp_servers.agent-desktop]
command = 'C:\Tools\agent-mcp\bin\agent-desktop.exe'
args = ["mcp"]
env = { AGENT_DESKTOP_BACKGROUND_ONLY = "1" }
```

**[Claude Code](https://code.claude.com/docs/en/mcp)** · Project `.mcp.json`

**Claude Desktop** · `%APPDATA%\Claude\claude_desktop_config.json`

```json
{
  "mcpServers": {
    "agent-desktop": {
      "command": "C:/Tools/agent-mcp/bin/agent-desktop.exe",
      "args": ["mcp"],
      "env": { "AGENT_DESKTOP_BACKGROUND_ONLY": "1" }
    }
  }
}
```

- 可选的 [Codex 技能](../skills/agent-mcp/SKILL.md)随 ZIP 提供。复制整个 `skills\agent-mcp` 到 `%USERPROFILE%\.agents\skills\agent-mcp`，新会话中用 `$agent-mcp` 调用。浏览器技能另存于 `bin\`，请保留其相对位置。
- For the optional [Codex skill](https://developers.openai.com/codex/skills), copy `skills\agent-mcp` from the ZIP to `%USERPROFILE%\.agents\skills\agent-mcp`. Invoke `$agent-mcp` in a fresh session. Keep the browser resources inside `bin\`.
- 撤销首页的用户级注册可用 `codex mcp remove agent-desktop` 或 `claude mcp remove --scope user agent-desktop`。手动配置只删除相应条目。扩展从客户端移除。
- To undo the user-level CLI setup, run `codex mcp remove agent-desktop` or `claude mcp remove --scope user agent-desktop`. For manual setup remove just that service entry. Uninstall extensions from the client.

新构建可将桌面服务参数设为 `["mcp", "--tools", "core"]`。它只列出 `desktop_list_windows`、`desktop_observe`、`desktop_act`、`desktop_wait`、`desktop_restore` 和 `desktop_skills_get`。默认 `["mcp"]` 包含全部接口。严格模式由环境变量单独控制。

For the six desktop tools above, start the new build with `mcp --tools core`. Keep `mcp` for the full catalog. The background-only environment setting applies to both profiles.

## Browser

从 ZIP 解压后的 `agent-mcp` 目录打开 PowerShell，下面两行注册命令只选当前客户端的一行。专用会话会保留登录。可用 `.\bin\agent-browser.exe install` 安装 Chrome for Testing，或通过服务环境变量 `AGENT_BROWSER_EXECUTABLE_PATH` 指定本机 Chrome 或 Edge 的绝对路径。

Open PowerShell in the extracted `agent-mcp` directory. Use just one of the two registration commands per client. Run `.\bin\agent-browser.exe install` for Chrome for Testing or set `AGENT_BROWSER_EXECUTABLE_PATH` in the service environment to the full path to an installed Chrome or Edge executable. Use a dedicated session per account.

```powershell
$browser = (Resolve-Path '.\bin\agent-browser.exe').Path
# Codex
codex mcp add agent-browser --env AGENT_BROWSER_SESSION=browser-a --env AGENT_BROWSER_HEADED=1 -- $browser mcp --tools 'core,tabs'
# Claude Code
claude mcp add --env AGENT_BROWSER_SESSION=browser-b --env AGENT_BROWSER_HEADED=1 --transport stdio --scope user agent-browser -- $browser mcp --tools 'core,tabs'
```

> 先列出专用会话的标签页。用后台新标签打开 https://example.com，读出标题，只关闭刚创建的任务页，再核对原标签。若本次启动了空会话，完成后关闭它。

> List the dedicated session's tabs. Open https://example.com in a new background tab, read its title, close just that tab and verify the original tabs. Close the session if this task started it and no other tabs remain.

首次启动可显示窗口。已有会话中，工具的目标标签和屏幕上选中的标签可能不同。需要人工操作时用 `workspace handoff`，交还后用 `workspace resume` 并重新读取页面。[会话与流程示例](../customizations/README.md#浏览器用法)

The first launch may show a window. The agent can target a different tab from the one you see. Use `workspace handoff` to pause the session for a person and `workspace resume` to return it to the agent. Take a new snapshot before continuing.

## Android

安装 [Android Platform-Tools](https://developer.android.com/tools/releases/platform-tools)，连接并授权测试设备。以下示例先启用只读模式。多台设备同时连接时，先用 `ANDROID_SERIAL` 指定目标。`unauthorized` 需要在设备端确认授权，`offline` 需要检查连接。

Install Android Platform-Tools and authorize a test device. Start read-only. If multiple devices are attached, set `ANDROID_SERIAL` in the server environment before inspecting a screen. Check for the `device` state. Authorize on the phone for `unauthorized` or check the connection for `offline`.

```powershell
$android = (Resolve-Path '.\bin\agent-android.exe').Path
& $android doctor
& $android devices
# Codex
codex mcp add agent-android --env AGENT_ANDROID_READ_ONLY=1 -- $android mcp
# Claude Code
claude mcp add --env AGENT_ANDROID_READ_ONLY=1 --transport stdio --scope user agent-android -- $android mcp
```

> 列出已授权的设备。只有一台时，读取前台应用包名，保持界面不变。

> List authorized devices. If exactly one is available, report its foreground package and leave the UI unchanged.

[Android CLI, input methods and test flows](../agent-android/README.md)

## Build

在源码仓库根目录运行，需 Windows、Rust MSVC 工具链和构建工具。仅给已有二进制打包时从第二步开始。发布前检查上游版本、许可证、校验值和安装测试。将示例版本号换为实际版本，输出目录使用新路径。

Run in a Windows source checkout with Rust MSVC and the Windows build tools. Skip the first line when packaging already built binaries. Use fresh output paths and the target release versions. The packaging scripts produce local files only.

```powershell
.\scripts\build-windows.ps1 -Release
.\scripts\check-customizations.ps1
.\scripts\package-windows.ps1 -Version 2026.12.12.1 -OutputDirectory "$env:TEMP\agent-mcp-2026.12.12.1"
.\scripts\build-desktop-mcpb.ps1 -Version 2026.12.12 -ReleaseTag v2026.12.12.1 -OutputDirectory "$env:TEMP\agent-desktop-2026.12.12"
```

The ZIP revision and MCPB bundle version are separate. The desktop executable has its own upstream version. The bundle job also generates `server.json` for a future [MCP Registry submission](https://modelcontextprotocol.io/registry/package-types). Generating this file leaves the directory listing unchanged.
