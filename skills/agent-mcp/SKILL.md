---
name: agent-mcp
description: 通过本机 agent-mcp 操作专用外部浏览器、Windows 原生窗口和 ADB 设备。用于网页或桌面交互、表单操作、截图、界面测试及结果核验。
---

# agent-mcp

网页用 `agent-browser`，原生窗口、菜单、系统提示和文件框用 `agent-desktop`，Android 界面用 `agent-android`。优先使用已注册的同名 MCP 服务。需要 CLI 时，从当前 Codex MCP 配置取得对应的可执行文件绝对路径，PowerShell 用 `&` 调用。网页始终走外部浏览器，只有用户明确指定复测或启用内置浏览器时才切换。

## 外部浏览器

首次使用运行 `agent-browser skills get core`。按客户端配置或任务要求选择专用会话，同一任务始终使用同一 `session`。CLI 调用传入 `--session <name>`。不同账号或工作区需要隔离时，使用各自的会话和持久配置目录。浏览器路径和窗口显示方式沿用该会话的配置。

1. 先用 `agent_browser_tab_list` 或 `tab list` 检查该会话，记下原有标签 ID。列出标签不会启动浏览器，`lifecycle.reused` 表示本次查询是否复用了运行中的浏览器。恢复任务时核对实际地址、页面身份、登录账号与业务权限。需要登录时走专用浏览器中的正常登录流程。
2. 对当前页取 `snapshot -i`，用本次快照返回的引用操作。例如在 PowerShell 中把引用写成 `'@e3'`。导航、弹层或界面更新后重新取快照。遇到浏览器原生遮挡时，通过桌面工具定位同一进程、窗口及实际可见的控件。
3. 操作完成后，读取最新页面状态，核对预期结果。提交、发送或保存返回超时，先查实际记录或回执再决定是否重试。
4. 新任务需要独立页时用 `agent_browser_tab_new` 的 `background: true` 或 `tab new --background <url>`，记录返回的标签 ID。工具当前页可能与用户看到的页面不同，先核对 URL 和标签 ID。
5. 先核对项目约定。要求保留的专用会话延续进程、窗口和登录，只有用户明确要求关闭时才按归属回收。其余会话在测试结束后重新列出标签，只清理本次创建、未被接管且无需保留的临时页。整个会话由本次启动且没有其他任务或需保留的页面时可关闭，保留配置目录和登录态。已有窗口和原有标签照常保留。不能仅凭空白地址或标题判断归属。个人浏览器和其他工具的登录数据均不接入。

启用 `core,tabs` 后，可用 `agent_browser_workspace_create` 登记已有专用会话。`agent_browser_workspace_switch` 返回会话名，后续调用继续显式传入。用户接管时用 `agent_browser_handoff` 暂停该会话，用户交还操作权后用 `agent_browser_resume`，立即重新观察目标。接管期间不要换会话绕过暂停。

需要紧凑快照时用 `agent_browser_fast_observe`。已确认的单步操作可用 `agent_browser_fast_act` 执行并观察。若返回 `actionCompleted: true` 且快照缺失，只重试观察。多个已确定的页面操作可用 `agent_browser_batch` 或 `agent_browser_workflow_run`。并行任务限已登记的独立本地会话，逐项查看结果和已完成步骤，避免重复提交。详见浏览器核心技能的 `references/commands.md` 和 `references/session-management.md`。

新版浏览器的普通点击、填写和批处理可以传 `observe: true`，读取 `data.observation` 里的页面变化。观察失败或被跳过时，先查动作自身的结果，避免重复提交。

## Windows 桌面

1. 从 `desktop_list_windows` 核对目标，传 `window_id` 给 `desktop_observe`。默认优先读控件树，内容不足时尝试本机 OCR，再返回目标窗口图像。只读控件树用 `mode: "tree"`，图标或自绘区域用 `mode: "image"`。遇到 `blank_suspected: true` 先核实窗口，暂停坐标操作。
2. 同一窗口中已经确定的动作可以交给 `desktop_act`。传 `window_id` 和 `steps`，每步写 `command` 与 `args`。例如 `set-value` 传 `ref_id` 和 `value`，再用 `wait` 传同一引用的 `element`、`predicate: "value"` 和 `value` 核对输入。界面可能变化时拆成两次调用，中间重新观察。
3. 用 `summary.satisfied_waits` 和各步回执检查成功条件。失败后读 `error.details.results`，已完成的步骤不会回滚。输入框有值只能证明填入，保存或发送仍要核实实际结果。

当桌面服务设置 `AGENT_DESKTOP_BACKGROUND_ONLY=1` 时，使用已核实窗口的新引用或 `window_id`。鼠标经过窗口或用户激活窗口时可以继续定向操作，无需切换焦点。页面或输入目标发生变化时先重新观察。遇到 `POLICY_DENIED` 就停下受限步骤，禁止绕过策略改用系统输入或剪贴板。

普通模式对已确认的窗口执行输入时会按需还原。后台路径无法执行且尚未投递时，可立即切前台使用系统鼠标或键盘，不需要等待用户空闲。单纯观察时保持窗口状态。严格模式下只能显式调用 `desktop_restore` 还原窗口，随后重新取快照。遇到 `blocking_window_id` 先观察弹窗，按任务授权决定如何处理。窗口位置、大小或 DPI 改变后重新截图。桌面输入锁只覆盖单次操作，同一窗口的多步任务要串行执行。

首次使用运行 `agent-desktop skills get desktop` 和 `agent-desktop skills get platform`。优先使用后台操作。先用 `desktop_list_windows` 核对目标进程、窗口标题和最小化状态，再用同一 `window_id` 获取新快照。其他会话正在使用该窗口时先协调时段。

- 控件有可用引用时，优先用语义点击或 `desktop_set_value`。自绘控件没有引用时，用 `desktop_screenshot` 截取指定窗口，把返回的 `capture_id`、同一 `window_id` 和图像像素 `xy` 传给 `desktop_mouse_click`。已知窗口客户区像素时传 `client: true`。
- 需要悬停展开菜单时，用 `desktop_hover` 传同一 `window_id`、`capture_id` 和菜单入口的 `xy`。它按系统悬停时间向该窗口发送移动和停留消息。`desktop_mouse_move` 只发送移动。先读回菜单，再按新截图里的菜单项点击。回执只说明消息已投递，界面没有展开时不能当作成功。旧 MCP 连接可通过 `desktop_batch` 执行同样的 `hover`。
- 对截图中的滚动区域，用 `desktop_mouse_wheel` 传 `window_id`、`capture_id`、截图内的 `x`、`y` 和滚动量 `dy` 或 `dx`。对同一输入子窗口内的拖动，用 `desktop_drag` 传相同的窗口和截图标识，以及 `from_xy` 和 `to_xy` 两个坐标字符串。操作后重新观察窗口。
- 对必须保持悬停的菜单，用 `desktop_hover_click` 一次完成悬停、匹配菜单项、按下、抬起和移开虚拟鼠标。传 `window_id`、`anchor`（入口）、`item`（菜单项）、`away`（菜单外空白处）和 `template_png`。三个点均为根窗口客户区像素，格式为字符串 `"x,y"`。将已观察到的菜单截图以 `item` 为中心裁成小 PNG，传其标准 Base64。旧 MCP 连接可通过 `desktop_batch` 执行 `hover-click`，在 `args` 中传相同参数。操作后分别核对目标页面和菜单收起状态。
- 对支持点击入口并保持展开的菜单，用 `desktop_menu_select` 传 `window_id`、`anchor`、`item`、`away` 和 `link_name`。工具通过后台窗口消息点击入口，在同一窗口查找名称和位置均匹配的可见链接，执行其默认动作，再移开虚拟指针。旧 MCP 连接可用 `desktop_batch` 执行 `menu-select` 并传相同参数。
- 菜单项名称和坐标以当前窗口的快照或截图为准。操作后核对目标界面的标题、控件或状态变化，并确认菜单已收起。结果不明确时先重新观察。
- 定向按键用 `desktop_press` 并传 `window_id`、`background: true` 和单个具名键 `combo`。输入文字传 `text`，严格模式下必须指定 `receiver_hwnd`。先确认输入框，再用该次后台点击回执中的 `target_hwnd`。部分投递或结果不明时先读回内容，避免重复输入。
- 已打开的 MCP 连接若仍显示旧参数，可通过 `desktop_batch` 执行一条 `press`，在该条目的 `args` 中传同样的 `window_id`、`text` 和 `receiver_hwnd`。新连接会直接提供这些参数。
- 动作后读回同一窗口的快照或截图，核对界面变化。收到 `delivered_unverified`、超时或部分投递时先对账。严格模式保持当前前台、系统鼠标和剪贴板。普通模式必要时直接接管，完成后检查原窗口是否恢复焦点。不要把已投递的点击自动再执行一次。

## Android

用 `devices` 确定设备，每次调用传相同的设备序列号，并核对设备已授权 ADB 调试。默认 `agent-android mcp` 提供原有 23 个工具，以及 `android_tap_target`、`android_input`、`android_scroll_to`、`android_crashes`、`android_run_flow`。独立的 `agent-android upstream mcp` 提供 13 个上游风格工具名，均由本地 Rust 实现。CLI 的新命令是 `tap-target`、`input`、`scroll-to`、`crashes` 和 `run-flow`。用对应工具族获取当前 `snapshot` 后，只把其引用和快照 ID 交给同一工具族，随后重新获取界面验证结果。两套引用和快照 ID 不可交叉使用。中文输入可使用另行安装的伴侣 App（需开启 Android 无障碍服务并提供访问令牌），原有 ADBKeyboard 路径也仍可用。项目规定的测试账号、发送对象和生产操作授权继续适用。
