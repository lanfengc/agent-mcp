# Windows 兼容性实测

[中文首页](../README.md) · [English results](#results) · [安装与校验](services.md)

## 2026-12-19 · 本地构建

以下结果来自本仓库的 Windows 程序，桌面基于 `1.4.1`，浏览器基于 `0.45.1`。没有使用个人浏览器资料或真实账号。

| 环境 | 通过的场景 | 限制 |
| --- | --- | --- |
| Windows 桌面 | 严格后台模式下，`desktop_observe` 读出离屏测试表单。`desktop_act` 完成填写、等待、保存、再等待，文件与控件内容一致，表单没有获得焦点。另一次故意让核验超时，后续操作停止 | 已投递的操作可能生效。核验超时后应先观察，避免重复提交。未运行会打开系统菜单和改动剪贴板的全量交互测试 |
| 普通模式前台接管 | 在当前输入桌面上用另一个窗口遮住目标。工具切到目标并通过 `SendInput` 点击。目标收到 1 次点击，遮挡窗口收到 0 次，结束后原前台窗口与光标位置均恢复 | 只验证了自建窗口。另一次按控件引用点击只触发一次，原焦点和光标恢复，`focus_returned` 返回 `false`。该字段还检查窗口层级，本次未单独验证层级 |
| 最小化窗口 | 普通模式用 CLI 后台点击和 MCP `desktop_act` 操作最小化的自建窗口。窗口恢复，每次测试各收到 1 次点击。严格和只读模式均未恢复或点击 | 仅观察时不主动恢复。严格模式保留显式 `restore` |
| 自绘窗口 | 控件树内容不足时，Windows OCR 读出自绘文字。空白测试画面返回 `blank_suspected`，最小化窗口保持最小化 | 画面可能确实为纯色。这一提示不能证明截图失败，也不能判断用户的意图 |
| Chromium 150.0.7871.24 | 有界面和无界面模式均通过后台标签、已有空白页保留、操作后观察、双会话、交接、恢复、关闭确认和三次持久配置重启 | 只用本地测试页面。首次有界面启动仍会创建浏览器窗口 |
| Edge 158.0.4370.33 | 修复隔离测试目录后，有界面与无界面均通过启动后等待 12 秒、原会话读回、后台标签点击、操作后观察、双会话、交接与恢复、关闭确认和连续三次重启 | 原测试环境缺少 Windows 标准应用数据目录，浏览器进程在启动后的快捷方式迁移中崩溃。[排查和修复记录](../customizations/README.md) |
| Edge 原生下载面板 | 从本机页面下载测试 ZIP，核对文件内容。点击文件行的“打开文件”，7-Zip 打开目标包并显示测试文本。点击同一行的“打开所在文件夹”，资源管理器打开正确目录并选中该 ZIP | 使用独立有界面配置和系统文件关联。未指定 CLI 下载路径。仅验证了本地 ZIP 文件 |

## 2026-12-12 · 已发布版本

2026-12-12 · Windows 11 Pro x64，内部版本 26300。桌面、浏览器和 Android 分别使用 `1.4.1`、`0.45.0` 和 `0.1.0`。下表记录这台机器上实际检查的场景。

| 环境 | 做了什么 | 结果和限制 |
| --- | --- | --- |
| Windows Forms 测试窗口 | 严格模式下定位两个文本框，分别输入英文和中文，点击保存，回读窗口和文件 | 两处内容匹配。首页演示这一轮采样 127 次，前台窗口、指针位置和剪贴板序列号均未变 |
| 屏幕外窗口截图 | 对同一个测试窗口做五次 CLI 截图 | 五张图相同，未反映输入变化。用新快照和保存文件核对。不能据此宣称屏幕外截图可用 |
| Chromium 150.0.7871.24 | 独立无界面会话，首次开页、后台新页、关闭后核对原标签、三次重开持久配置 | 通过。任务页报告 `hidden`，原页 ID 保留。重开未多出启动页。双会话、交接、恢复和关闭检查通过 |
| Edge 158.0.4370.33 | 在空白隔离配置中启动无界面浏览器 | 在写入 `DevToolsActivePort` 前退出。该环境的后台标签和下载待验证。以往可见 Edge 的下载操作见[历史记录](../customizations/README.md#本次验证) |
| Android Platform-Tools 37.0.1 | 真实 ADB 客户端连接模拟的零设备服务，检查 `doctor`、`devices` 及缺少 ADB 的错误 | 能区分没有设备和 `ADB_NOT_FOUND`。未连接真机，未验证输入和点击 |
| Codex CLI 0.177.1、Claude Code 2.1.346 | 在临时用户目录注册、读回配置、移除各服务 | 验证了路径、参数和环境变量。未使用真实账号运行模型任务 |
| 桌面 MCPB | 校验清单，解压后用清单配置启动服务，检查初始化与工具列表 | 严格模式已启用，列出 77 个工具。未在 Claude Desktop 图形界面安装 |

## 演示如何核验

1. 建立一个不会激活的屏幕外 Windows Forms 窗口，仅含测试数据。用 `list-windows` 匹配进程 ID 和唯一标题，检查未聚焦。通过 `snapshot --window-id` 确认控件。
2. 开启 `AGENT_DESKTOP_BACKGROUND_ONLY=1`。逐个点击已核实的编辑框，取每次回执中的 `target_hwnd`，分别给 `press --window-id … --receiver-hwnd … --text …` 指定接收控件。每次输入后重新读取快照。
3. 点击保存，再核对窗口中的文字、保存状态和本地测试文件。演示由表单自行导出五个状态并放慢播放，右侧为各步结果摘要。采样只比较窗口标识、光标坐标和剪贴板序列号，不读取剪贴板内容。

单次采样无法排除两次采样之间的短暂变化。实际应用可能自行激活、弹窗或忽略定向消息。请先用空白文档测试，报告问题时不要提交账号信息或私人屏幕内容。

## Results

### Local build on 2026-12-19

- **Desktop 1.4.1 with local changes.** The strict background test read an off-screen form, set a value, waited for it, saved the form and checked the result against the file. The form stayed unfocused. A failed verification stopped later steps. Check the window before retrying an action that may already have reached it.
- **Window capture.** Windows OCR read text in a custom-drawn fixture. A blank frame raised `blank_suspected`. A minimized window stayed minimized. Tests that open system menus or change the clipboard were skipped.
- **Browser 0.45.1 with Chromium 150.0.7871.24.** Headed and headless checks passed for background tabs, existing blank tabs, post-action observations, isolated sessions, handoff, resume, close confirmation and three restarts of a persistent profile.
- **Edge 158.0.4370.33.** On an isolated Windows desktop, a headed browser kept the original tab ID and reported the second page as hidden. After 18 seconds the button click returned the expected text and title. A separate three-restart test left no spare startup tab. The incomplete Windows test profile caused a browser crash during startup. After fixing the profile layout, both headed and headless runs kept the same session through a 12-second pause and passed the full local workflow suite.
- **Native downloads.** Edge downloaded a ZIP from a local test page. Its contents matched the expected bytes. The file row opened that archive in 7-Zip. The folder action opened File Explorer with that ZIP selected.
- **Ordinary desktop input.** Both a CLI click and an MCP action restored a minimized test window and reached the button once. Strict mode and read-only mode left it minimized. With a covering window on the interactive desktop, the target received one physical click and the covering window received none. The original foreground window and cursor position were restored. A separate reference click also restored both, but its `focus_returned` check reported `false`. That check includes the window stacking order, which we did not verify separately.

### Release on 2026-12-12

Windows 11 Pro x64 build 26300, 2026-12-12. The release executables were desktop 1.4.1, browser 0.45.0 and Android 0.1.0.

| Environment | What we verified | Limits |
| --- | --- | --- |
| Windows Forms | The strict CLI wrote an English title and Chinese text to separate controls in a background form. A click saved a file. Both the fresh UI snapshot and the file matched. | The foreground window, pointer position and clipboard sequence number stayed unchanged across 127 samples in the featured run. Sampling can miss brief changes. |
| Off-screen capture | Five CLI screenshots of the changing form were identical. | The test form exported the five frames in the slowed-down demo. Its right panel summarizes actual checks. The CLI screenshots could not verify the changes. |
| Chromium 150.0.7871.24 | An isolated headless session kept the original target ID while a background tab reported `hidden`. Three persistent-profile restarts produced no extra startup tab. Dual sessions, handoff, resume and close passed. | A visible first launch can still open a window. |
| Edge 158.0.4370.33 | Headless startup exited before writing `DevToolsActivePort` in the isolated environment. | Background tabs and downloads remain unverified in this run. Earlier visible Edge tests are recorded [separately](../customizations/README.md#本次验证). |
| Android Platform-Tools 37.0.1 | An actual ADB client with a simulated empty device list reported zero devices. A missing executable returned `ADB_NOT_FOUND`. | No physical device or emulator was exercised. |
| Codex CLI 0.177.1 and Claude Code 2.1.346 | Added, inspected and removed the three service configurations in isolated user directories. | No model session with a real account. |
| Desktop MCPB | The manifest passed validation. Launching the unpacked server confirmed strict mode and 77 tools. | Installation through the Claude Desktop UI remains untested. |

The demo matches the test process and window title, confirms the form is unfocused, then obtains a receiver handle for each field from a targeted click. Each text action is checked against a new snapshot. Only the clipboard sequence number was sampled. No clipboard data or personal windows were recorded.

[Report a reproducible issue](https://github.com/lanfengc/agent-mcp/issues/new/choose) with app and Windows versions, the selected mode and a short test using dummy data.
