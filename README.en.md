# agent-mcp

**Keep typing while Codex or Claude works in another Windows app.**

[Download for Windows x64](https://github.com/lanfengc/agent-mcp/releases/latest) · [简体中文](README.md) · [Compatibility tests](docs/compatibility.md#results) · [Setup by service](docs/services.md)

Strict background mode directs input to a specific window and control. It leaves your physical pointer, system keyboard and clipboard alone. It also keeps minimized windows minimized during input and capture. The target app can still open dialogs or take focus.

![The desktop CLI enters an English title and Chinese text into a background test form. It clicks Save and checks both the window and the saved file.](docs/strict-background.gif)

The Windows Forms test app exported a frame after each step. The release CLI performed the input and click. The panel on the right summarizes the checks. [Test method and limits](docs/compatibility.md#results)

## Pick one service

| Task | Start here |
| --- | --- |
| Read a window, fill in a form or capture a Windows app | Desktop quick start below |
| Reuse browser sign-ins, open a background tab or hand control to a person | [Browser setup and first task](docs/services.md#browser) |
| Inspect an Android phone or emulator and run a test flow over ADB | [Android setup and first task](docs/services.md#android) |

Each executable works on its own as a PowerShell CLI or a local stdio MCP server. The release binaries run without Rust or Node.js.

## Desktop quick start

Pick one download from [Releases](https://github.com/lanfengc/agent-mcp/releases/latest). **Both the desktop extension and the commands below enable strict background mode.** The standalone EXE defaults to regular mode.

- **Claude Desktop** users can open `agent-desktop-strict-…-windows-x64.mcpb` in a client that permits local extensions. Review its permissions, install it and skip to the read-only prompt. It packages just the desktop server.
- **Codex, Claude Code and manual setup** use `agent-mcp-v…-windows-x64.zip`. Extract it to a permanent location. Keep the whole `bin\` folder. Open PowerShell in the extracted `agent-mcp` directory containing `bin\`. If Windows reports a missing `VCRUNTIME140.dll`, install the Microsoft Visual C++ Redistributable for x64.

[Check your download](docs/services.md#verify) before installing. If you already have a service with this name, [edit the existing configuration](docs/services.md#desktop) to preserve your settings.

### Codex

```powershell
$desktop = (Resolve-Path '.\bin\agent-desktop.exe').Path
codex mcp add agent-desktop --env AGENT_DESKTOP_BACKGROUND_ONLY=1 -- $desktop mcp
```

### Claude Code

```powershell
$desktop = (Resolve-Path '.\bin\agent-desktop.exe').Path
claude mcp add --env AGENT_DESKTOP_BACKGROUND_ONLY=1 --transport stdio --scope user agent-desktop -- $desktop mcp
```

These commands register the service for the current user. On a signed-in, unlocked Windows desktop, open a blank Notepad window. Start a fresh client session and try a read-only task.

> Use agent-desktop to find Notepad. Report only the number of matching windows, whether the window is minimized and whether you can see its editor. Stop if multiple windows match. Do not type or switch windows.

Check the connection with `/mcp` in Codex or Claude Code. [Manual setup, optional skill and removal](docs/services.md#desktop)

## Scope and permissions

- Strict mode can still change the target app. Only grant trusted clients access to the intended window. Moving the pointer over the window or bringing it to the foreground does not pause the agent.
- Ordinary mode restores a minimized target for input. If a supported background action cannot be delivered, the tool can take focus and use the physical pointer or keyboard immediately. Strict mode requires an explicit restore. Input stops when a dialog disables the target. Some custom controls ignore window messages. When an action returns `delivered_unverified`, read the result before retrying it.
- Strict mode applies only to the desktop service. Starting a browser may show a window. Dedicated sessions retain sign-in data, so separate accounts and tasks. Android requires ADB and an authorized device.

## Credits and maintenance

| Component | Origin | Work in this project |
| --- | --- | --- |
| `agent-desktop` | [Vercel Labs v1.4.1](https://github.com/vercel-labs/agent-desktop/releases/tag/v1.4.1) · Apache-2.0 | Window observation, scoped actions and checks, targeted input and strict mode |
| `agent-browser` | [Vercel Labs v0.45.1](https://github.com/vercel-labs/agent-browser/releases/tag/v0.45.1) · Apache-2.0 | Persistent sessions, handoff, background tabs and download controls |
| `agent-android` | Written by lanfengc · [MIT](agent-android/LICENSE) | Rust ADB client, element selection, flow assertions and crash logs |

[Build and package on Windows](docs/services.md#build) · [Upgrade and regression log in Chinese](customizations/README.md) · [Third-party notices](THIRD_PARTY_NOTICES.md) · [Report a compatibility issue](https://github.com/lanfengc/agent-mcp/issues/new/choose)
