# 本地优化记录与升级流程

本仓库维护两个上游项目的 Windows 版本。升级时以 [第三方声明](../THIRD_PARTY_NOTICES.md) 中各项目的 `Snapshot` 为共同基线，合入新版变更，保留本地实现。独立开发的 `agent-android` 不参与上游合并。

## 2026-12-12 · Windows 分发修订 v2026.12.12.1

- 三个 EXE 沿用 v2026.12.12。新增[英文首页](../README.en.md)、[按服务配置](../docs/services.md)、[实测范围](../docs/compatibility.md)和桌面演示。普通模式和原有配置继续可用。
- 首页桌面示例和单独的 MCPB 扩展显式启用严格后台模式。ZIP 保留三套入口、浏览器技能、可选 Codex 技能、许可和使用文档。Android 示例用当次查找结果里的引用和快照 ID，避免 PowerShell 将裸引用解释为参数展开。
- 打包时逐项核对 ZIP 的文件哈希。MCPB 解包后按清单启动服务，检查严格模式和工具列表。发布包分别提供 SHA-256。构建命令见[打包说明](../docs/services.md#build)。
- 验证 Codex 和 Claude Code 的用户级服务注册、读取和移除。PowerShell 中将浏览器的 `'core,tabs'` 作为一个参数传递。此轮未用真实账号执行模型任务，未在 Claude Desktop 中安装扩展。Edge 后台标签和 Android 真机结果仍待补充。

## 2026-12-12

| 范围 | 本次改动 | 后续升级需要保留的行为 |
| --- | --- | --- |
| 严格后台模式 | 桌面 CLI 与 MCP 共用可选环境变量 `AGENT_DESKTOP_BACKGROUND_ONLY=1`。用户激活窗口或移入鼠标时，仍可向目标定向投递，不自动切换焦点 | 批量执行前检查全部命令。禁止系统输入、光标回退、剪贴板、临时还原和跨会话重启。显式 `restore --window-id` 使用 `SW_SHOWNOACTIVATE`。默认关闭。 |
| 投递目标 | 严格模式下，`press --text` 固定到指定接收控件，投递前复核归属和可用性。禁用窗口可报告 `blocking_window_id` | 已发出的消息不能撤回。部分投递后先回读。新截图记录可用的窗口 DPI，缩放变化时旧坐标返回 `STALE_REF`。保留同一 Windows 用户下的跨进程单次输入锁。 |
| 浏览器后台标签 | `tab list` 不启动浏览器，已有浏览器时报告 `lifecycle.reused=true`。`tab new --background` 和 MCP 的 `background: true` 保持原标签的可见状态 | 首次创建标签只复用此次启动且历史记录表明未使用的启动页。已有空白页、用户页面及外接会话不参与复用。测试按标签 ID 和会话归属清理。 |
| 桌面 | 从 1.4.0 合入 1.4.1 的文本回读、原生编辑、窗口限定操作及 UI 自动化修复 | `--window-xy` 仍可点击可见控件，`--window-id` 配合 `--xy` 仍可走后台消息。保留定向按键、中文输入、滚轮、拖动、菜单、OCR、最小化截图、执行策略和会话恢复。 |
| 浏览器 | 保留 0.45.0 上游基线，修复有界面 Edge 的动态标题、下载面板和浮动目标抢占标签问题 | 按会话保留登录状态，可选临时配置。新标签页首次导航不重复开空白页。默认下载目录可从面板打开文件和所在文件夹，显式下载路径与无界面下载照常工作。 |
| 工作空间 | 按当前命名空间登记已有或新建的具名会话。暂停状态落盘，恢复后沿用原窗口 | 原会话名、独立资料目录和登录状态保留。交接成功后，该会话拒绝自动操作、关闭和仪表板输入。网络限制和浏览器事件处理继续工作。 |
| 快速反馈 | 复用交互快照的增量能力，单次调用可完成动作和观察 | 观察失败时报告动作已完成，避免重复点击。显式请求完整快照可重建引用。 |
| 任务编排 | 复用批处理命令解析器，增加条件、循环、并行和分步结果 | 校验计划后再执行。保持当前工具组权限、动作策略、域名限制和确认流程。失败后可识别已完成的步骤。 |
| 升级流程 | 增加独立于上游目录的合并预览、定制清单、发布前检查和分发校验 | 不整目录覆盖，冲突和删除单独审查。候选程序没有通过检查时保留现有分发版本。 |
| 平台清理 | 删除 8 篇 Linux 和 macOS 排障文档及失效的 macOS 性能探针测试，改用 Windows 版依赖审查工具。将两组原本仅 Unix 运行的浏览器测试移植到 Windows | [Windows 范围清单](windows-only.json) 记录已裁剪的目录和文件。保留 Windows 主机可用的 Git Bash 脚本、共享构建依赖和 Windows 端 ADB 工具。 |

工作空间和流程设计参考了 [AgenticBrowser](https://github.com/opencue/agenticbrowser) 的使用方式。功能直接实现在 Rust CLI 和现有浏览器守护进程内，仍分发三个可执行文件。页面脚本沿用已获允许的 `eval`，没有增加本机脚本执行器。

### 本次验证

- **严格后台模式**　确认 CLI 拒绝 `--headed`，MCP 允许查询和显式还原，整批预检拒绝受限组合键和未指定接收控件的文本。23 项后台输入、窗口和截图测试在系统空闲时全部通过。Release 在屏幕外自建窗口上完整投递中文和非 BMP 字符，最小化时拒绝投递，显式还原后重新输入成功，禁用目标返回弹窗 ID 和 `not_delivered`。完整流程与单独还原分别采样 108 和 25 次，前台、光标和剪贴板序列号均保持不变。未在用户正在使用的桌面运行会打开系统菜单、写剪贴板或操纵真实窗口的全量 Windows 测试。
- **桌面回归**　CLI、核心库和 FFI 共 2,981 项通过、1 项默认忽略。格式、Clippy、架构、源码限制和分发检查通过。桌面 Release 入口与构建产物的 SHA-256 均为 `80E945947390AE576BCF429BE7A7F153FA3F224866B5575992626D5188C3679F`。
- **上游合并回放**　以升级前的仓库副本和真实上游标签重放桌面 1.4.0 到 1.4.1 的 78 个提交。预览列出 128 个新增、343 个修改、14 个删除、95 个待审项，另有 1,408 个其他平台的路径变更单独记录。后台输入的 `src/dispatch/keyboard_mouse.rs` 及其测试被正确标为需要审查。以上数字来自历史回放，当前工作区已完成这次版本整合。
- **发布**　桌面和浏览器的源码检查、隔离冒烟测试、技能资源逐文件校验均通过。两个旧入口都被本次升级检查拦截。浏览器按 Release 构建，临时使用 16 个代码生成单元并关闭 LTO，项目默认构建配置未变。Rust 产物、Windows 入口和 Node 启动器所用程序的 SHA-256 一致，均为 `BA7BFB5DEB3806C4CB3269036D8FDD35D0A628D45B00DF2AE61B8DCDA8F284E6`。
- **后台标签**　使用 Chromium 150 验证 CLI 和 MCP。浏览器未启动时列表为空，首次创建后只有一个标签。另开后台标签后读到 `hidden`，工具可获取新页快照，关闭新标签后原页的 ID 和标题保持不变。隔离的 Windows 桌面和无界面模式均已验证。测试完成后关闭临时会话。
- **持久会话重开**　恢复旧页时，浏览器可能先报告旧标签，稍后才创建本次的启动页。现在先等待本次唯一地址出现，再核对该页的导航历史，避免过早补开空白页。等待上限为 5 秒。最终修复后，标签相关定向测试 14 项通过、8 项默认忽略。调试版和发布版各连续三次重开同一份有界面 Chromium 配置，每次均只看到原页和新任务页。关闭任务页后只剩原页。
- **Edge 验证范围**　本次在隔离环境中启动 Edge 158 时，进程在写入 `DevToolsActivePort` 前退出，修改前的入口也能复现。后台标签在 Edge 上仍待实测。此前在有界面 Edge 中验证了快照、交接、恢复、关闭和下载面板打开文件及所在文件夹。本次用独立 Chromium 会话回归了点击后读回、双会话并行、交接与恢复、关闭确认和资料目录保留。
- **浏览器 Rust 回归**　修正会话回执后，使用 16 MiB 测试线程栈和显式 Chromium 路径复跑单元测试，2,702 项通过、375 项默认忽略、2 项失败。集成测试 55 项通过、6 项默认忽略。其中路径参数测试要求环境变量为空，取消测试用的浏览器路径后该组 7 项全部通过。余下的 `native::flow::net::tests::a_name_counts_as_local_only_if_it_still_resolves_locally` 在原导入版本和本次修改前的程序上也失败。本机将 `example.com` 解析为 `198.18.2.35`，触发了与断言预期不同的地址分类。保留原网络限制和断言。
- **文档和桌面依赖**　浏览器文档测试 54 项、路由测试 427 项、类型检查和生产构建均通过。Windows 版 cargo-deny 的公告、许可、禁用项及来源审查均通过，保留两条未遇到所列许可的提示。桌面发布版本一致性和 npm 包检查通过。

## 浏览器用法

在 PowerShell 中从仓库根目录运行。下例只读页面信息，`research` 是示例会话。已有专用会话可直接按原名登记。登记不会启动浏览器，`switch` 返回会话标识，后续调用要显式传入，避免多个任务争用同一个默认值。

```powershell
$ab = (Resolve-Path '.\bin\agent-browser.exe').Path
& $ab --session research workspace create
& $ab workspace list
& $ab --session research workspace switch
& $ab --session research --headed open https://example.com
& $ab --session research --json fast-observe --full
'["get","title"]' | & $ab --session research --json fast-act
```

人工接管时用 `& $ab --session research workspace handoff`。命令等待正在执行的操作结束，暂停状态在进程重启后仍有效。交还控制权后用 `& $ab --session research workspace resume`，再取完整快照确认页面和账号。接管只约束本工具，页面自身的脚本、已发出的请求和其他程序仍能运行。需要结束工作空间时用 `workspace close`，它在成功关闭后取消登记并保留持久资料。普通 `close` 只关闭会话。

下面的条件读取前一个成功结果中 `data.title` 的值，匹配时读取两次地址。指针缺失会停止该任务，未匹配时可以用 `else` 指定其他步骤。

```powershell
@'
{
  "steps": [
    {"command":["get","title"]},
    {"if":{"pointer":"/title","equals":"Example Domain"},
     "then":[{"repeat":2,"steps":[{"command":["get","url"]}]}],
     "else":[{"command":["get","title"]}]}
  ]
}
'@ | & $ab --session research --json workflow run
```

多个任务使用不同的本地会话。并行计划把每个会话写在 `jobs` 中，结果与输入顺序一致。不同名字指向同一默认资料路径时会拒绝并行。使用外接浏览器、共享配置目录或恢复配置的任务应分别执行。

```powershell
& $ab --session compare workspace create
@'
{"jobs":[
  {"session":"research","steps":[{"command":["get","title"]}]},
  {"session":"compare","steps":[{"command":["open","https://example.com"]},{"command":["get","title"]}]}
]}
'@ | & $ab --json workflow run
```

- MCP 配置保留 `--tools core,tabs`。新增 `agent_browser_workspace_create`、`agent_browser_workspace_list`、`agent_browser_workspace_switch`、`agent_browser_workspace_close`、`agent_browser_handoff`、`agent_browser_resume`、`agent_browser_fast_observe`、`agent_browser_fast_act`、`agent_browser_workflow_run`。该配置下也能使用现有的 `agent_browser_batch`。更新可执行文件后，重新连接 MCP 服务才能加载新工具清单。已在运行的旧浏览器守护进程需要在方便时关闭并按原会话名重开，才能具备新版守护进程的拦截和并行检查。
- 单次工作流最多 200 个页面动作，最多嵌套 8 层，循环 1 到 20 次，并行 2 到 4 个已登记会话。CLI 的工作流和快速操作输入最多 1 MiB。只接受页面操作，具体示例见[命令参考](../bin/skill-data/core/references/commands.md)。
- 工作流不会回滚已完成的操作。检查各任务的 `success`、`steps`、`failure.path`、`code`、`attempted` 和循环序号。某个任务失败时其他任务可以继续。若结果不确定，先核对实际页面或回执。`fast-act` 返回 `actionCompleted: true` 且观察为空时只重试观察。快照、查询结果和链接可能包含账号数据，请勿收录到升级记录中。

## 下一次升级

1. 核对上游正式发布页、稳定标签、提交 SHA、许可和变更说明。保留本地改动，确认工作目录与 Git 状态。上游全局安装命令不会合入本仓库的定制。分发程序从本地源码构建。
2. 在仓库外准备对应上游的 Git 克隆，确保包含已记录的基线对象和目标标签。安装 Git 和 Python 3，在仓库根目录运行以下命令。`$target` 应是已经核实的新稳定标签，`$clone` 是该项目本地克隆的根目录。桌面项目使用 `-Project agent-desktop`。

   ```powershell
   $preview = .\scripts\prepare-upstream.ps1 -Project agent-browser -Upstream $clone -Target $target
   $report = Get-Content -LiteralPath (Join-Path $preview 'manifest.json') -Raw -Encoding UTF8 | ConvertFrom-Json
   $report | Select-Object project, baseline, targetTag, targetCommit
   $report.conflicts | Format-Table path, reason
   $report.deleted | Format-Table path
   ```

3. 预览脚本离线读取基线、当前工作树和新标签，只写独立临时目录。它包含未暂存的编辑和未忽略的新文件。审查 `added`、`modified` 和 `changes/`，分批应用适合 Windows 的变更。单独处理 `deleted` 和 `conflicts/`，重命名按增删审查。新目录、未识别的裁剪目录、链接和双方都改过的二进制文件需要手动决定。清单中已裁剪且本地不存在的其他平台文件只列入 `excludedPlatforms`，记录路径和 Git 对象信息。相同路径下已有的本地工作仍会进入合并检查。预览成功仍可能存在冲突。脚本不判断最新版本，也不会自动执行上游脚本。
4. 对照下表检查实际行为。若上游已经实现同等功能，先证明已有调用方式和测试仍然通过，再合并重复实现。保持各子项目独立的清单、锁文件和构建方式。同步更新 [第三方声明](../THIRD_PARTY_NOTICES.md) 的版本和 SHA、README、帮助、技能及本站文档。把本次合入内容、保留项、冲突处理和实测结果追加到本文件。
5. 运行 [AGENTS.md](../AGENTS.md) 规定的对应项目测试。桌面实测需要空闲且解锁的 Windows 会话。源代码检查识别已登记的关键接入点，行为验证还需要项目测试和真机检查。代码改名或迁移时同步调整 [检查清单](contracts.json) 和对应测试，先验证新旧行为相同。
6. 运行以下检查。只更新浏览器时使用示例的跳过参数。构建脚本先校验源码和候选程序，随后分项目替换文件，在对应的 `target/publish-*/previous/` 保留上一份供恢复。发布中途移动失败时尝试还原该组文件。确认新程序和技能一致后再提交，审查版本化的 `bin/` 产物。合并预览工具自身的离线回归使用 `.\scripts\tests\prepare-upstream.ps1`。

   ```powershell
   .\scripts\check-customizations.ps1 -SourceOnly
   .\scripts\build-windows.ps1 -Release -SkipDesktop -SkipAndroid
   .\scripts\check-customizations.ps1
   ```

7. 如需验证浏览器实际行为，向下列命令提供本机 Chromium 可执行文件的绝对路径。它使用隔离的临时目录与本地页面，测试冷启动前的标签列表、首个后台标签、既有空白页保留、连续三次打开同一份配置、快捷操作、不同会话并行、交接、关闭确认和资料目录保留。首次启用有界面 Edge 后，另行检查原生下载面板。

   ```powershell
   .\scripts\test-customizations.ps1 -Project agent-browser -Executable (Resolve-Path '.\bin\agent-browser.exe').Path -BrowserPath $browserPath
   ```

| 检查项目 | 主要位置 | 实际验证 |
| --- | --- | --- |
| 工作空间、接管和控制权 | `agent-browser/cli/src/local/workspace.rs`、`main.rs`、`connection.rs`、`native/daemon.rs`、`native/stream/websocket.rs` | 登记、暂停、拒绝自动操作、手动浏览、恢复、关闭，核对登录保留与其他会话独立。 |
| 组合操作 | `cli/src/local/dispatch.rs`、`local/workflow.rs`、`local/workflow/`、`mcp/workspaces.rs` | 单步成功但观察失败、错误计划、未选分支、循环上限、并行结果、工具权限和确认。 |
| 持久资料和下载 | `native/actions.rs`、`native/browser.rs`、`native/state.rs` | 用测试账号重开同名会话，验证临时模式不复用资料。用 Edge 下载无害文本，点开文件并定位文件夹，核对显式路径下载及动态标题。 |
| Windows 后台输入和策略 | `agent-desktop/src/dispatch/`、`src/command_policy/`、`crates/core/`、`crates/windows/` | 验证前台和后台定向输入、接收控件变更、弹窗、DPI 变化、显式还原和焦点保持。保留菜单、截图、OCR、只读限制和交互锁检查。 |
