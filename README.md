# agent-mcp

**让 Codex 或 Claude 在后台操作 Windows 应用，你可以继续在前台打字。**

[下载 Windows x64 版](https://github.com/lanfengc/agent-mcp/releases/latest) · [English](README.en.md) · [兼容性实测](docs/compatibility.md) · [完整配置](docs/windows.md)

严格后台模式把输入发往指定窗口和控件。它不移动真实鼠标、不模拟系统键盘、不读写剪贴板，也不会为了截图或输入自动还原最小化窗口。应用自身仍可能弹窗或获取焦点。

![严格后台实测。桌面 CLI 向测试表单写入英文标题和中文正文，点击保存，再核对文件与窗口内容。](docs/strict-background.gif)

上图由 Windows Forms 测试窗口逐步导出。发布版 CLI 实际执行了输入和点击，右侧显示每步核验结果。[查看测试方法和适用范围](docs/compatibility.md)

## 先选一个服务

| 想做什么 | 从哪里开始 |
| --- | --- |
| 在 Windows 上读窗口、后台填表或截图 | 下面的桌面快速开始 |
| 在专用浏览器中保留登录、开后台标签、交给用户再接着做 | [浏览器配置与试用](docs/services.md#browser) |
| 通过 ADB 读取 Android 真机或模拟器界面、执行测试 | [Android 配置与试用](docs/services.md#android) |

三个程序均可独立使用，支持 PowerShell 命令和本地 stdio MCP。运行发布版无需安装 Rust 或 Node.js。

## 桌面快速开始

在 [Releases](https://github.com/lanfengc/agent-mcp/releases/latest) 选择一种安装方式。**下面的快速开始和桌面扩展都会启用严格后台模式**，直接运行 EXE 时该模式默认关闭。

- **Claude Desktop** 可下载 `agent-desktop-strict-…-windows-x64.mcpb`，在允许安装本地扩展的客户端打开并核对权限。它只包含桌面服务。安装后直接试用下面的指令。
- **Codex、Claude Code 或手动配置** 可下载 `agent-mcp-v…-windows-x64.zip`，解压到固定位置，保留整个 `bin\`。在包含 `bin\` 的 `agent-mcp` 目录打开 PowerShell。若系统提示缺少 `VCRUNTIME140.dll`，请安装 Microsoft Visual C++ Redistributable x64。

两个包均提供 [SHA-256 校验步骤](docs/services.md#verify)。已有同名服务时请[修改原配置](docs/windows.md)，避免重复注册或覆盖原有设置。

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

以上命令按当前用户注册。在已登录并解锁的 Windows 桌面上，新建一份空白记事本，开启新的客户端会话。先让助手做一次只读检查。

> 用 agent-desktop 找到记事本。只告诉我有几个匹配窗口、是否最小化，以及能否看到编辑区。匹配不唯一时停下，不要输入或切换窗口。

可以在 Codex 或 Claude Code 中用 `/mcp` 检查连接。[手动配置、可选技能和卸载](docs/services.md#desktop)

## 使用边界

- 严格后台模式仍可修改目标内容。只授权可信客户端操作指定窗口。鼠标经过窗口或把它切到前台不会自动暂停任务。
- 普通模式操作最小化窗口时会按需还原。后台无法执行且确认尚未投递时，可立即切到前台，使用真实鼠标或键盘。严格后台模式只按明确请求还原。目标被弹窗禁用时，工具会停止投递。部分自绘控件不响应后台输入，收到 `delivered_unverified` 后请读回结果，避免重复提交。
- 桌面模式只约束桌面服务。浏览器首次启动可能显示窗口。专用会话会保留登录资料，请按任务和账号隔离。Android 需要 ADB 和设备授权。

## 项目来源与维护

| 组件 | 来源 | 本项目的工作 |
| --- | --- | --- |
| `agent-desktop` | [Vercel Labs v1.4.1](https://github.com/vercel-labs/agent-desktop/releases/tag/v1.4.1) · Apache-2.0 | 窗口识别、同窗操作与核验、定向输入和严格后台模式 |
| `agent-browser` | [Vercel Labs v0.45.1](https://github.com/vercel-labs/agent-browser/releases/tag/v0.45.1) · Apache-2.0 | 持久会话、人工接管、后台标签和下载体验 |
| `agent-android` | lanfengc 独立开发 · [MIT](agent-android/LICENSE) | Rust ADB 客户端、界面定位、带断言的测试流程和崩溃日志 |

[功能与源码构建](docs/windows.md) · [升级与回归记录](customizations/README.md) · [第三方声明](THIRD_PARTY_NOTICES.md) · [反馈兼容性问题](https://github.com/lanfengc/agent-mcp/issues/new/choose)
