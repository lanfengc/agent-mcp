# Windows 配置与功能参考

[中文首页](../README.md) · [English](../README.en.md) · [实测结果](compatibility.md)

以下示例展示三个可独立运行的服务。桌面采用普通模式，浏览器采用可见的专用会话。若已按首页注册过某个服务，请在原有配置上修改并保留所需环境变量。使用桌面扩展包的用户无需再注册同一个服务。

## 在 Codex 中使用

只复制需要的服务段落，合并到个人配置 `%USERPROFILE%\.codex\config.toml`，把示例中的 `C:\Tools\agent-mcp` 换为实际安装路径。浏览器示例启用常用操作与标签页工具，并使用可见的 `browser-a` 专用会话。

```toml
[mcp_servers.agent-desktop]
command = 'C:\Tools\agent-mcp\bin\agent-desktop.exe'
args = ["mcp"]

[mcp_servers.agent-browser]
command = 'C:\Tools\agent-mcp\bin\agent-browser.exe'
args = ["mcp", "--tools", "core,tabs"]
env = { AGENT_BROWSER_HEADED = "1", AGENT_BROWSER_SESSION = "browser-a" }

[mcp_servers.agent-android]
command = 'C:\Tools\agent-mcp\bin\agent-android.exe'
args = ["mcp"]
```

保存后开启新的 Codex 会话。在终端运行 `codex mcp list` 可核对注册的服务，在 Codex CLI 会话中输入 `/mcp` 可查看可用工具。[Codex MCP 文档](https://developers.openai.com/codex/mcp)

如果希望 Codex 自动选择工具并核验操作结果，可将仓库的 `skills\agent-mcp\` 整个目录复制到 `%USERPROFILE%\.agents\skills\agent-mcp\`，然后在新会话中用 `$agent-mcp` 调用。[仓库技能说明](../skills/agent-mcp/SKILL.md) · [Codex 技能目录](https://developers.openai.com/codex/skills)

## 在 Claude 中使用

Claude Code 和 Claude Desktop 可以使用同一份 JSON。将下方 `command` 改成实际绝对路径。如果配置文件已存在，仅将需要的服务合并到已有的 `mcpServers` 对象中。

- **Claude Code**　将配置保存到要使用这些工具的项目根目录下的 `.mcp.json`。在该目录启动 `claude`，首次使用时确认项目 MCP 服务，然后输入 `/mcp` 查看连接状态。[Claude Code MCP 文档](https://code.claude.com/docs/en/mcp)
- **Claude Desktop**　将配置保存到 `%APPDATA%\Claude\claude_desktop_config.json`，完全退出并重新打开客户端，在设置的本地 MCP 服务列表查看连接状态。[Claude Desktop 本地服务配置](https://py.sdk.modelcontextprotocol.io/get-started/real-host/#claude-desktop)

```json
{
  "mcpServers": {
    "agent-desktop": {
      "command": "C:/Tools/agent-mcp/bin/agent-desktop.exe",
      "args": ["mcp"]
    },
    "agent-browser": {
      "command": "C:/Tools/agent-mcp/bin/agent-browser.exe",
      "args": ["mcp", "--tools", "core,tabs"],
      "env": {
        "AGENT_BROWSER_HEADED": "1",
        "AGENT_BROWSER_SESSION": "browser-b"
      }
    },
    "agent-android": {
      "command": "C:/Tools/agent-mcp/bin/agent-android.exe",
      "args": ["mcp"]
    }
  }
}
```

## 试用示例

配置完成后，可以在 Codex 或 Claude 中试用这些指令。

- “用 agent-browser 在专用会话打开 `https://example.com`，读取页面标题，列出可点击的链接。”
- “用 agent-desktop 列出已打开的窗口，找到记事本，把窗口标题和编辑区内容读给我。”
- “用 agent-android 列出已授权设备。如果只有一台，读取它当前的应用包名和界面快照。”

需要点击或输入时，先让助手核对实际账号及目标，用当前快照中的控件引用操作，再读取同一目标确认结果。提交或发送遇到超时时，先查页面记录或回执，再决定是否重试。

## 我在这个项目里做了什么

### agent-desktop 的 Windows 改动

- `desktop_observe` 接收 `window_id`。默认先查看 UI Automation 控件树，控件与文字不足时对原窗口截图并在本机做 OCR。没有可用文字时，将图像交给当前 Codex 或 Claude。无需配置额外模型。可传 `mode` 选择 `tree`、`ocr` 或 `image`。只希望返回控件信息时选 `tree`。
- `desktop_act` 在一个窗口里执行已确定的步骤。操作前检查整组参数，每步核对目标，失败后停止。通过 `wait` 明确验证预期结果。[调用示例](../agent-desktop/apps/docs/content/docs/commands/batch.mdx)。
- 保留默认的完整工具列表。桌面服务启动参数 `mcp --tools core` 仅提供列窗口、观察、操作、等待、显式还原和技能查询。严格后台模式仍由 `AGENT_DESKTOP_BACKGROUND_ONLY=1` 单独控制。

**普通模式（默认）**　对已确认的目标执行输入时，按需还原最小化窗口，完成后保持还原。先尝试后台操作。控件点击、整窗坐标点击或输入需要前台且确认尚未投递时，可立即切换焦点并使用系统鼠标或键盘，不等待用户空闲。操作完成后尝试归还焦点和光标。若焦点已经转移到第三个窗口，工具不会再去切回原窗口。单纯观察不触发这种输入回退。显式 `focus` 让指定控件保持焦点。`focus_returned: false` 表示回读时未能同时确认原前台窗口与窗口层级，操作本身可能已经成功。

**严格后台模式（可选）**　在 Codex 的 `[mcp_servers.agent-desktop]` 配置中合并 `env = { AGENT_DESKTOP_BACKGROUND_ONLY = "1" }`，Claude 的对应服务使用 `"env": { "AGENT_DESKTOP_BACKGROUND_ONLY": "1" }`。保留已有环境变量，重启该 MCP 服务后生效。默认关闭，CLI 也可通过同名环境变量启用。

严格模式下，鼠标经过目标窗口、切到前台查看进度都可以继续操作。工具使用控件引用或定向窗口消息，不移动真实鼠标，不模拟系统键盘，不读写剪贴板，也不自动切回原窗口。用 `press --text` 输入文字时，必须同时指定 `--window-id` 和已核实的 `--receiver-hwnd`。

严格模式下，截图和输入都不会临时还原最小化窗口。需要还原时，显式执行 `restore --window-id <id>`，工具请求 Windows 还原且不激活窗口。应用自身仍可能激活或弹窗。目标被禁用时停止投递，能识别可见弹窗时返回 `blocking_window_id`。窗口移动、尺寸或已记录的 DPI 改变后，重新截图再用 `capture_id` 操作。

严格模式拒绝 `--headed`、光标回退和其他窗口管理命令。批处理会先检查全部命令，随后逐步核对目标。遇到 `POLICY_DENIED` 停下该步骤，已完成的操作不会撤销。下列可选的光标回退和临时还原仅适用于普通模式。

- **后台输入**　可以向指定窗口及其子控件发送点击、悬停、滚轮、拖拽、具名按键和 Unicode 文本。后台鼠标操作通过原生 Windows 窗口消息完成，默认保留前台焦点和真实光标位置。窗口有多个输入框时，`press` 可用 `--receiver-hwnd` 指定已核实的子控件。
- **窗口坐标**　v1.4.1 增加了 `mouse-click --window-id ID --window-xy X,Y`，从整个窗口左上角量取像素，查找并点击该位置的可见控件。需要向被遮挡窗口发送后台消息时，沿用 `--window-id ID --xy X,Y`。两种参数不能混用。
- **后台菜单**　`hover-click` 将悬停、匹配菜单项截图和点击合成一次操作，适合鼠标一移开就收起的菜单。对点击后保持展开的菜单，`menu-select` 可按链接名称和位置核对目标，再通过 UI Automation 激活。
- **截图与 OCR**　窗口截图包含 `window_id`、`capture_id`、边界和时间。后台点击可用 `--capture-id` 按图像像素定位，也可用 `--client` 指定客户区坐标。窗口移动、缩放或截图过期时会返回 `STALE_REF`，有效期默认 10 秒，可通过 `AGENT_DESKTOP_MAX_CAPTURE_AGE_MS` 调整。`screenshot --ocr` 返回文字和位置，`--ocr-query` 还能返回匹配文字的中心点。
- **最小化窗口与回执**　CLI 可以临时还原最小化窗口来截图，完成后再次最小化。默认的无头 MCP 截图会保留窗口状态。后台点击另可按需选择 `--semantic`、`--cursor-fallback` 或 `--restore-minimized`。收到 `delivered_unverified` 表示输入已投递，实际结果需要从同一窗口的新快照确认。
- **会话与执行控制**　服务进程具备 `SeTcbPrivilege` 时，可从非交互会话切换到活动用户桌面执行命令。可通过 `AGENT_DESKTOP_READ_ONLY`、`AGENT_DESKTOP_ALLOWED_COMMANDS` 和 `AGENT_DESKTOP_AUDIT_LOG` 分别设置只读模式、允许的命令和审计日志。

### agent-browser 的 Windows 改动

- v0.45.1 在点击、填写等命令上支持 `--observe`，MCP 参数为 `observe: true`。通过 `data.observation` 获取页面变化。原有的 `fast-observe`、`fast-act` 和工作区接口继续可用。

- **工作空间和接管**　使用 `--session NAME workspace create` 登记会话。接管时运行 `workspace handoff`，在原窗口完成手动操作后运行 `workspace resume`，再取新快照。关闭工作空间会保留原有登录资料。
- **快速操作和工作流**　`fast-observe` 读取紧凑的交互快照，`fast-act` 在一次调用中执行动作并读取结果。`workflow run` 支持条件、限次循环和 2 到 4 个独立工作空间并行。已有的 `core,tabs` 配置可以使用这些工具。详见[操作示例和限制](../customizations/README.md#浏览器用法)。
- **Edge 标签和下载**　列出标签时刷新动态标题。在使用默认下载目录的本地有界面 Chromium 中，保留下载面板的打开文件和打开所在文件夹功能。显式指定下载目录时沿用原有下载管理方式。
- **按会话保留登录**　本地启动 Chromium 时，默认按会话名使用独立的持久配置目录。复用同一个会话，重启后仍可沿用 Cookie、站点存储和缓存。需要从空白状态测试时，可设置 `AGENT_BROWSER_EPHEMERAL_PROFILE=1` 启动临时会话。
- **后台标签**　`tab list` 在未启动的会话中返回空列表。使用 `tab new --background <url>` 或 `agent_browser_tab_new` 的 `background: true` 时，后续工具调用操作新标签，原先可见的标签仍保持选中。首次启动浏览器仍可能显示窗口。
- **首次打开页面**　自行启动的 Chromium 可以在默认新标签页执行第一次 `open`。`tab new` 只复用本次启动且确认未使用的启动页。浏览器先恢复上次的页面时，工具会等候自己的启动页，保留原有空白页和业务页。5 秒内仍未找到启动页就返回错误。
- **Windows 分发**　将原生 CLI、Node 启动器和构建流程适配到 Windows，并把可执行文件和它所读取的技能资源一起放进 `bin\`。MCP 默认加载 `core` 工具组，示例增加了 `tabs`。需要全部工具时可将 `--tools` 的值改为 `all`。

### 我开发的 agent-android

- 我用 Rust 实现了 ADB 命令行和 stdio MCP 服务。可以列出设备、读取前台应用、截图、获取界面树，并按文字、控件 ID、描述或快照引用定位元素。用引用操作时，同时传入生成它的 `snapshot_id`。
- 默认 MCP 服务提供 28 个 `android_*` 工具。在设备与应用管理、点击、滑动等基础操作上，我加入了按目标点击（`android_tap_target`）、文本输入（`android_input`）、滚动查找（`android_scroll_to`）、崩溃日志（`android_crashes`）和带断言的流程执行（`android_run_flow`）。
- 常规操作使用 ADB。需要输入中文时可使用已启用的 ADBKeyboard，或为 `android_input` 配置带无障碍权限和访问令牌的伴侣应用。设置 `AGENT_ANDROID_READ_ONLY=1` 可限制为观察操作。设备配置、兼容接口和流程文件示例见 [Android 使用说明](../agent-android/README.md)。

## 从源码构建

在 Windows 上安装 Rust（MSVC 工具链）及 Visual Studio C++ 构建工具后，从仓库根目录运行构建脚本。

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\build-windows.ps1 -Release
```

脚本分别构建三个 Rust 可执行文件，刷新 `bin\` 中的程序和浏览器技能，并将浏览器程序复制到 `agent-browser\bin\` 供 Node 启动器使用。`agent-desktop` 和 `agent-android` 的最低 Rust 版本为 1.89。开发浏览器的 Node 启动器或仪表板另需 Node.js 22 和 pnpm 11，可在 `agent-browser\` 中运行 `corepack pnpm install --frozen-lockfile` 安装依赖，再用 `pnpm build:native` 构建原生入口。

三个子项目各自管理依赖和锁文件。升级上游时按[优化记录与合并流程](../customizations/README.md)先生成三方合并预览，审查新增功能、冲突和删除项。构建脚本在发布前检查定制代码和候选程序。改动源码或浏览器技能后，使用 `-Release` 重新构建，再运行 `.\scripts\check-customizations.ps1` 验证分发目录。提交格式和各项目测试见[仓库约定](../AGENTS.md)，版本和完整补丁清单见[第三方声明](../THIRD_PARTY_NOTICES.md)。
