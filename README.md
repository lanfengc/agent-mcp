# agent-mcp

agent-mcp 让 Codex、Claude 等 MCP 客户端在 Windows 上操作浏览器、桌面应用和 Android 设备。三个工具都可以从 PowerShell 单独调用，也可以由客户端通过标准输入输出（stdio）启动。

| 工具 | 用途 | 项目来源与许可 |
| --- | --- | --- |
| `agent-desktop` | 读取原生窗口的控件树，按窗口截图、识别文字和发送后台输入 | 引自 Vercel Labs 的 [agent-desktop v1.4.0](https://github.com/vercel-labs/agent-desktop/releases/tag/v1.4.0)（`43d839c`），Apache-2.0 |
| `agent-browser` | 操作专用外部浏览器，读取网页快照、填写表单和切换标签页 | 引自 Vercel Labs 的 [agent-browser v0.45.0](https://github.com/vercel-labs/agent-browser/releases/tag/v0.45.0)（`f0a9835`），Apache-2.0 |
| `agent-android` | 通过 ADB 操作 Android 真机和模拟器，读取界面、定位控件和运行测试流程 | 我使用 Rust 独立开发，采用 [MIT 许可证](agent-android/LICENSE) |

## 快速开始

仓库的 `bin\` 已包含三个 Windows 可执行文件。在仓库根目录打开 PowerShell，运行以下命令检查入口。移动工具时请保留整个 `bin\` 目录，浏览器会从旁边的 `skill-data\` 和 `skills\` 读取技能资源。

```powershell
.\bin\agent-desktop.exe --version
.\bin\agent-browser.exe --version
.\bin\agent-android.exe --version
```

- **浏览器**　首次使用可以运行 `.\bin\agent-browser.exe install` 下载 Chrome for Testing。已有 Chrome 的用户也可以在下方 `agent-browser` 的 `env` 中将 `AGENT_BROWSER_EXECUTABLE_PATH` 设为 `chrome.exe` 的绝对路径。
- **Windows 桌面**　在已登录并解锁的 Windows 会话中打开目标应用。首次使用可以让助手先列出窗口，核对窗口标题和进程，再读取该窗口的快照。
- **Android**　安装 Android SDK Platform-Tools，在设备上开启并授权 USB 调试，或通过无线 ADB 连接。运行 `.\bin\agent-android.exe doctor` 检查 ADB 路径，再用 `.\bin\agent-android.exe devices` 确认目标序列号的状态为 `device`。同时连接多台设备时，可在 `agent-android` 服务的 `env` 中设置 `ANDROID_SERIAL`。

### 在 Codex 中使用

将以下条目合并到个人配置 `%USERPROFILE%\.codex\config.toml`，把示例中的 `E:\Source\agent-mcp` 换为实际仓库路径。浏览器示例启用常用操作与标签页工具，并使用可见的 `codex-work` 专用会话。

```toml
[mcp_servers.agent-desktop]
command = 'E:\Source\agent-mcp\bin\agent-desktop.exe'
args = ["mcp"]

[mcp_servers.agent-browser]
command = 'E:\Source\agent-mcp\bin\agent-browser.exe'
args = ["mcp", "--tools", "core,tabs"]
env = { AGENT_BROWSER_HEADED = "1", AGENT_BROWSER_SESSION = "codex-work" }

[mcp_servers.agent-android]
command = 'E:\Source\agent-mcp\bin\agent-android.exe'
args = ["mcp"]
```

保存后开启新的 Codex 会话。在终端运行 `codex mcp list` 可核对注册的服务，在 Codex CLI 会话中输入 `/mcp` 可查看可用工具。[Codex MCP 文档](https://developers.openai.com/codex/mcp)

如果希望 Codex 自动选择工具并核验操作结果，可将仓库的 `skills\agent-mcp\` 整个目录复制到 `%USERPROFILE%\.agents\skills\agent-mcp\`，然后在新会话中用 `$agent-mcp` 调用。[仓库技能说明](skills/agent-mcp/SKILL.md) · [Codex 技能目录](https://developers.openai.com/codex/skills)

### 在 Claude 中使用

Claude Code 和 Claude Desktop 可以使用同一份 JSON。将下方 `command` 改成实际绝对路径。如果配置文件已存在，将三个服务合并到已有的 `mcpServers` 对象中。

- **Claude Code**　将配置保存到要使用这些工具的项目根目录下的 `.mcp.json`。在该目录启动 `claude`，首次使用时确认项目 MCP 服务，然后输入 `/mcp` 查看连接状态。[Claude Code MCP 文档](https://code.claude.com/docs/en/mcp)
- **Claude Desktop**　将配置保存到 `%APPDATA%\Claude\claude_desktop_config.json`，完全退出并重新打开客户端，在设置的本地 MCP 服务列表查看连接状态。[Claude Desktop 本地服务配置](https://py.sdk.modelcontextprotocol.io/get-started/real-host/#claude-desktop)

```json
{
  "mcpServers": {
    "agent-desktop": {
      "command": "E:/Source/agent-mcp/bin/agent-desktop.exe",
      "args": ["mcp"]
    },
    "agent-browser": {
      "command": "E:/Source/agent-mcp/bin/agent-browser.exe",
      "args": ["mcp", "--tools", "core,tabs"],
      "env": {
        "AGENT_BROWSER_HEADED": "1",
        "AGENT_BROWSER_SESSION": "claude-work"
      }
    },
    "agent-android": {
      "command": "E:/Source/agent-mcp/bin/agent-android.exe",
      "args": ["mcp"]
    }
  }
}
```

### 试用示例

配置完成后，可以在 Codex 或 Claude 中试用这些指令。

- “用 agent-browser 在专用会话打开 `https://example.com`，读取页面标题，列出可点击的链接。”
- “用 agent-desktop 列出已打开的窗口，找到记事本，把窗口标题和编辑区内容读给我。”
- “用 agent-android 列出已授权设备。如果只有一台，读取它当前的应用包名和界面快照。”

需要点击或输入时，先让助手核对实际账号及目标，用当前快照中的控件引用操作，再读取同一目标确认结果。提交或发送遇到超时时，先查页面记录或回执，再决定是否重试。

## 我在这个项目里做了什么

### agent-desktop 的 Windows 改动

- **后台输入**　可以向指定窗口及其子控件发送点击、悬停、滚轮、拖拽、具名按键和 Unicode 文本。后台鼠标操作通过原生 Windows 窗口消息完成，默认保留前台焦点和真实光标位置。窗口有多个输入框时，`press` 可用 `--receiver-hwnd` 指定已核实的子控件。
- **后台菜单**　`hover-click` 将悬停、匹配菜单项截图和点击合成一次操作，适合鼠标一移开就收起的菜单。对点击后保持展开的菜单，`menu-select` 可按链接名称和位置核对目标，再通过 UI Automation 激活。
- **截图与 OCR**　窗口截图包含 `window_id`、`capture_id`、边界和时间。后台点击可用 `--capture-id` 按图像像素定位，也可用 `--client` 指定客户区坐标。窗口移动、缩放或截图过期时会返回 `STALE_REF`，有效期默认 10 秒，可通过 `AGENT_DESKTOP_MAX_CAPTURE_AGE_MS` 调整。`screenshot --ocr` 返回文字和位置，`--ocr-query` 还能返回匹配文字的中心点。
- **最小化窗口与回执**　CLI 可以临时还原最小化窗口来截图，完成后再次最小化。默认的无头 MCP 截图会保留窗口状态。后台点击另可按需选择 `--semantic`、`--cursor-fallback` 或 `--restore-minimized`。收到 `delivered_unverified` 表示输入已投递，实际结果需要从同一窗口的新快照确认。
- **会话与执行控制**　服务进程具备 `SeTcbPrivilege` 时，可从非交互会话切换到活动用户桌面执行命令。可通过 `AGENT_DESKTOP_READ_ONLY`、`AGENT_DESKTOP_ALLOWED_COMMANDS` 和 `AGENT_DESKTOP_AUDIT_LOG` 分别设置只读模式、允许的命令和审计日志。

### agent-browser 的 Windows 改动

- **按会话保留登录**　本地启动 Chromium 时，默认按会话名使用独立的持久配置目录。复用同一个会话，重启后仍可沿用 Cookie、站点存储和缓存。需要从空白状态测试时，可设置 `AGENT_BROWSER_EPHEMERAL_PROFILE=1` 启动临时会话。
- **修复首次打开页面时多出的空白标签**　自行启动的 Chrome 如果只有默认新标签页，第一次 `open` 会直接在该页导航。已有业务标签页时仍优先使用已有页面。
- **Windows 分发**　将原生 CLI、Node 启动器和构建流程适配到 Windows，并把可执行文件和它所读取的技能资源一起放进 `bin\`。MCP 默认加载 `core` 工具组，示例增加了 `tabs`。需要全部工具时可将 `--tools` 的值改为 `all`。

### 我开发的 agent-android

- 我用 Rust 实现了 ADB 命令行和 stdio MCP 服务。可以列出设备、读取前台应用、截图、获取界面树，并按文字、控件 ID、描述或快照引用定位元素。用引用操作时，同时传入生成它的 `snapshot_id`。
- 默认 MCP 服务提供 28 个 `android_*` 工具。在设备与应用管理、点击、滑动等基础操作上，我加入了按目标点击（`android_tap_target`）、文本输入（`android_input`）、滚动查找（`android_scroll_to`）、崩溃日志（`android_crashes`）和带断言的流程执行（`android_run_flow`）。
- 常规操作使用 ADB。需要输入中文时可使用已启用的 ADBKeyboard，或为 `android_input` 配置带无障碍权限和访问令牌的伴侣应用。设置 `AGENT_ANDROID_READ_ONLY=1` 可限制为观察操作。设备配置、兼容接口和流程文件示例见 [Android 使用说明](agent-android/README.md)。

## 从源码构建

在 Windows 上安装 Rust（MSVC 工具链）及 Visual Studio C++ 构建工具后，从仓库根目录运行构建脚本。

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\build-windows.ps1 -Release
```

脚本分别构建三个 Rust 可执行文件，刷新 `bin\` 中的程序和浏览器技能，并将浏览器程序复制到 `agent-browser\bin\` 供 Node 启动器使用。`agent-desktop` 和 `agent-android` 的最低 Rust 版本为 1.89。开发浏览器的 Node 启动器或仪表板另需 Node.js 22 和 pnpm 11，可在 `agent-browser\` 中运行 `corepack pnpm install --frozen-lockfile` 安装依赖，再用 `pnpm build:native` 构建原生入口。

三个子项目各自管理依赖和锁文件。更新引入项目时，按版本提交导入源码并重新应用本地补丁。改动源码或浏览器技能后，使用 `-Release` 重新构建，将 `bin\` 产物与对应改动一同审查。提交格式和验证命令见[仓库约定](AGENTS.md)，引入版本和完整补丁清单见[第三方声明](THIRD_PARTY_NOTICES.md)。
