---
name: agent-mcp
description: 通过本机 agent-mcp 操作专用外部浏览器、Windows 原生窗口和 ADB 设备。用于网页或桌面交互、表单操作、截图、界面测试及结果核验。
---

# agent-mcp

网页用 `agent-browser`，原生窗口、菜单、系统提示和文件框用 `agent-desktop`，Android 界面用 `agent-android`。优先使用已注册的同名 MCP 服务。需要 CLI 时，从当前 Codex MCP 配置取得对应的可执行文件绝对路径，PowerShell 用 `&` 调用。网页始终走外部浏览器，只有用户明确指定复测或启用内置浏览器时才切换。

## 外部浏览器

首次使用运行 `agent-browser skills get core`。普通任务固定使用 `codex-work`，CS2 工作区使用 `cs2-project`。每次 MCP 调用都传同一 `session`，CLI 的每条命令均加 `--session <name>`。以可见窗口启动工具自己的 Chromium 浏览器，使用该会话独有的持久配置目录。本机浏览器路径和可见窗口设置见 MCP 的 `env`，使用 CLI 时传入相同设置。

1. 先检查该会话的标签页，再选择或打开目标页面。恢复任务时核对实际地址、页面身份、登录账号与业务权限。仅操作已确认属于该会话的窗口或标签页。需要登录时走专用浏览器中的正常登录流程。
2. 对当前页取 `snapshot -i`，用本次快照返回的引用操作。例如在 PowerShell 中把引用写成 `'@e3'`。导航、弹层或界面更新后重新取快照。遇到浏览器原生遮挡时，通过桌面工具定位同一进程、窗口及实际可见的控件。
3. 操作完成后，读取最新页面状态，核对预期结果。提交、发送或保存返回超时，先查实际记录或回执再决定是否重试。
4. 平时保留专用窗口及配置目录，浏览器自然退出后用同一会话重新启动。个人浏览器、其他工具的配置目录和登录数据均不接入。用户明确要求关闭时，只关闭指定的自有会话。

## Windows 桌面

首次使用运行 `agent-desktop skills get desktop` 和 `agent-desktop skills get platform`。京麦、微信小店等原生工作台默认在后台操作。先用 `desktop_list_windows` 核对进程、店铺、窗口和最小化状态，再用同一 `window_id` 取新鲜快照。其他会话正在使用窗口时先协调时段。

- 控件有可用引用时，优先用语义点击或 `desktop_set_value`。自绘控件没有引用时，用 `desktop_screenshot` 截取指定窗口，把返回的 `capture_id`、同一 `window_id` 和图像像素 `xy` 传给 `desktop_mouse_click`。已知窗口客户区像素时传 `client: true`。
- 需要悬停展开菜单时，用 `desktop_hover` 传同一 `window_id`、`capture_id` 和菜单入口的 `xy`。它按系统悬停时间向该窗口发送移动和停留消息。`desktop_mouse_move` 只发送移动。先读回菜单，再按新截图里的菜单项点击。回执只说明消息已投递，界面没有展开时不能当作成功。旧 MCP 连接可通过 `desktop_batch` 执行同样的 `hover`。
- 对截图中的滚动区域，用 `desktop_mouse_wheel` 传 `window_id`、`capture_id`、截图内的 `x`、`y` 和滚动量 `dy` 或 `dx`。对同一输入子窗口内的拖动，用 `desktop_drag` 传相同的窗口和截图标识，以及 `from_xy` 和 `to_xy` 两个坐标字符串。操作后重新观察窗口。
- 对必须保持悬停的菜单，用 `desktop_hover_click` 一次完成悬停、匹配菜单项、按下、抬起和移开虚拟鼠标。传 `window_id`、`anchor`（入口）、`item`（菜单项）、`away`（菜单外空白处）和 `template_png`。三个点均为根窗口客户区像素，格式为字符串 `"x,y"`。将已观察到的菜单截图以 `item` 为中心裁成小 PNG，传其标准 Base64。旧 MCP 连接可通过 `desktop_batch` 执行 `hover-click`，在 `args` 中传相同参数。操作后分别核对目标页面和菜单收起状态。
- 对支持点击入口并保持展开的菜单，用 `desktop_menu_select` 传 `window_id`、`anchor`、`item`、`away` 和 `link_name`。工具通过后台窗口消息点击入口，在同一窗口查找名称和位置均匹配的可见链接，执行其默认动作，再移开虚拟指针。旧 MCP 连接可用 `desktop_batch` 执行 `menu-select` 并传相同参数。
- 微信小店的「商品管理 → 商品列表」使用 `desktop_menu_select`，`link_name` 填 `"商品列表"`。在 96 DPI、1416×1044 客户区的布局中，入口为 `"148,286"`，菜单项为 `"372,266"`，菜单外空白处为 `"621,123"`。可用[菜单文字截图](assets/wechat-shop-product-list.png)核对，按当前窗口的缩放和位置更新坐标。操作前确认店铺及当前页；操作后从同一窗口读到文档「小店 商品列表」及字段「商品名称」「商品ID」「库存」，并确认侧栏弹层里的同名链接已消失。若回读仍在首页，记录导航未完成。
- 定向按键用 `desktop_press` 并传 `window_id`、`background: true` 和具名键 `combo`。输入文字传 `text`。如果没有可核实的焦点控件，先确认输入框，再用该次后台点击回执中的 `target_hwnd` 作为 `receiver_hwnd`。
- 已打开的 MCP 连接若仍显示旧参数，可通过 `desktop_batch` 执行一条 `press`，在该条目的 `args` 中传同样的 `window_id`、`text` 和 `receiver_hwnd`。新连接会直接提供这些参数。
- 动作后读回同一窗口的快照或截图，核对界面变化。收到 `delivered_unverified`、超时或部分投递时先对账。后台任务中保持当前前台、系统鼠标和剪贴板，最小化窗口等待恢复后再取图。前台输入、临时还原和移动真实鼠标只用于用户明确授权的前台任务。

## Android

用 `devices` 确定设备，每次调用传相同的设备序列号，并核对设备已授权 ADB 调试。默认 `agent-android mcp` 提供原有 23 个工具，以及 `android_tap_target`、`android_input`、`android_scroll_to`、`android_crashes`、`android_run_flow`。独立的 `agent-android upstream mcp` 提供 13 个上游风格工具名，均由本地 Rust 实现。CLI 的新命令是 `tap-target`、`input`、`scroll-to`、`crashes` 和 `run-flow`。用对应工具族获取当前 `snapshot` 后，只把其引用和快照 ID 交给同一工具族，随后重新获取界面验证结果。两套引用和快照 ID 不可交叉使用。中文输入可使用另行安装的伴侣 App（需开启 Android 无障碍服务并提供访问令牌），原有 ADBKeyboard 路径也仍可用。项目规定的测试账号、发送对象和生产操作授权继续适用。
