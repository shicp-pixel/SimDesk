# SimDesk · 仿真工作站助手

基于 Rust 的 Windows 仿真工作站助手，支持局域网多台工作站登录状态监控、会话时长查看、空闲提醒和一键远程桌面连接。

界面使用内嵌 HTML/CSS/JS 和 WebView2，Rust 负责 WTS 查询、状态判断、凭据、配置、托盘及启动远程桌面。无中心服务器，不需要在工作站安装 SimDesk 服务。

## 界面预览

连接前，先看哪台工作站还有名额。卡片显示在线人数、登录账号、登录时间和会话时长，已断开的会话也会单独标注。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/dark.png">
  <img alt="SimDesk 工作站概览，五台工作站中两台空闲、两台可用、一台已满" src="docs/screenshots/overview.png" width="100%">
</picture>

*SimDesk v1.0.0-beta.5 模拟截图，工作站、地址和账号均为示例。标题栏、字体和图标与 Windows 实机显示可能略有差异。*

<details>
<summary>列表视图 · 对比多台工作站的登录情况</summary>

![工作站列表](docs/screenshots/list.png)

</details>

<details>
<summary>工作站管理 · 导入、导出和调整顺序</summary>

![工作站管理](docs/screenshots/management.png)

每台工作站可以单独设置最大登录人数，并选择是否将已断开的会话计入占用。

![编辑工作站](docs/screenshots/edit.png)

</details>

<details>
<summary>空闲提醒 · 选择关注的工作站和提醒方式</summary>

![空闲提醒](docs/screenshots/alerts.png)

</details>

## 首次使用

1. 在运行 Windows 10/11 x64 的办公电脑上，将 SimDesk.exe 放在固定的本地目录，双击启动。需要 Microsoft Edge WebView2 Runtime。无需以管理员身份运行客户端。
2. 打开“账号管理”，输入自己在工作站上的本地用户名和密码。只填用户名，不带计算机名前缀。如果不保存，查询会使用办公电脑的当前身份。
3. 在“工作站管理”先添加一台可信工作站。支持私有 IPv4 地址、名称、端口（默认 3389）、最大登录人数（默认 2）、备注及排序。核对账号和状态后再添加其余机器。不要导入未经核对的地址。
4. 主界面可搜索账号、名称、IP，按状态筛选，切换卡片或列表。默认每 10 秒刷新，支持单台及全部刷新。配置导出为 JSON，导入会替换清单，订阅需重新核对。导出的 IP 和备注可能属于内部信息，请仅在团队内分享。
5. 点击“远程连接”启动 Windows mstsc。已满或状态不确定时会二次确认。应用不执行踢人、断开或注销。如果 Windows 提示中断其他用户，请取消并先与对方确认。
6. 点击铃铛订阅指定工作站，或在“空闲提醒”中订阅任意工作站。支持单次和持续，只有已满变为可用或空闲时才提醒。系统通知设置可能影响托盘通知显示。右击托盘图标可彻底退出。

## 如何理解状态

- 空闲、可用、已满依据 Windows 返回的活动会话及本机配置估算。统计包含已登录的控制台用户。自定义上限不会改变 Windows 配置、策略或授权。登录时长包含断开时间。
- 已断开的会话默认不占用名额。编辑工作站时可单独开启“已断开会话计入占用名额”。未满且存在其他过渡状态时显示“待确认”。后台仿真可能仍在运行。无空闲提醒也不能推断计算资源是否充足。
- 查询失败不会显示为空闲。明确网络或主机不可达时显示离线。超时、拒绝访问、信息不完整等显示查询异常。单台查询超时约 8 秒，最多 6 台并行。遇到明确的密码错误或锁定错误会暂停，核实账号后手动刷新。
- WTS 查询使用 Windows 自带的远程桌面服务和 RPC，和远程桌面登录使用不同的访问条件。远程桌面可连接不保证可以读取其他会话。错误 5 需检查会话查询权限和本地账号远程限制，1722 需检查 RPC 与网络策略。请由 IT 按最小权限配置，不要关闭防火墙或 UAC。
- Microsoft 参考文档 [WTSEnumerateSessionsW](https://learn.microsoft.com/windows/win32/api/wtsapi32/nf-wtsapi32-wtsenumeratesessionsw) · [WTSQuerySessionInformationW](https://learn.microsoft.com/windows/win32/api/wtsapi32/nf-wtsapi32-wtsquerysessioninformationw)

## 本机数据

设置位于 %LOCALAPPDATA%\SimDesk\settings.json。WebView2 配置也在该目录。GNU 便携版首次启动会解包版本化主程序及 WebView2Loader.dll 至同一用户目录。MSVC 构建静态链接加载器。开机启动为当前用户的 Run 项，初始关闭。移动文件后请重新开关一次。

个人凭据保存于当前 Windows 用户的凭据管理器 SimDesk/Workstation。启动连接时会创建对应 IP 的 TERMSRV 凭据，遇到已有其他凭据不会覆盖。更换账号、清除账号或删除对应工作站时清理本应用创建的对应凭据。Windows 策略可能要求再次输入密码。卸载前先关闭开机启动并清除账号，退出托盘后再删除程序和本机数据目录。

## 构建与验证

Windows x64 建议使用 Rust stable（最低 1.88）、Visual Studio C++ 工具和 Windows SDK，在 Developer PowerShell 中执行

~~~powershell
cargo test --locked --lib
cargo build --locked --release
~~~

产物位于 target/release/SimDesk.exe。另支持 Linux 下安装 MinGW-w64 和 Rust x86_64-pc-windows-gnu target 后运行 bash package.sh，生成 dist/SimDesk.exe。界面测试使用 Python Playwright 和 Chromium，运行 python tests/ui.py。可通过环境变量 CHROMIUM 指定浏览器路径。

当前为未签名试用版。发布给全员前，分别在专业工作站版和 Server 上验证无用户、单用户、满员、断开、重连、权限不足、休眠恢复和通知。建议与目标机任务管理器“用户”页交叉核对。仅使用测试账号及空闲机器，避免影响已有仿真。

## Beta 2 白屏排查

更新前先右击系统托盘里的 SimDesk，选择“退出”。直接点窗口右上角的关闭按钮可能只是隐藏旧版。解压新包后启动，确认标题栏出现 Beta 2。保留原设置和凭据。

此版将内嵌页面改为应用内固定地址，改用自动填充窗口的 WebView，关闭 GPU 加速并单独存放 WebView2 缓存。前端等待后端应答时会重发就绪信号。启动后约 6 秒仍未收到绘制信号会重试，约 15 秒仍未收到会弹出原生诊断提示。可在资源管理器打开 %LOCALAPPDATA%\SimDesk\startup.log 查看最近一次启动阶段。日志不记录账号、密码、IP 或会话内容。

## Beta 3 · 关于与更新

“关于”页面提供 [作者主页](https://github.com/shicp-pixel)、[项目仓库](https://github.com/shicp-pixel/SimDesk) 和 [发行版](https://github.com/shicp-pixel/SimDesk/releases) 入口。点击“检查更新”后，程序通过 Windows WinHTTP 匿名请求 GitHub API，比较前 100 条发行版中的最高语义版本（含预发布，忽略草稿），并尝试读取 main 分支的源码版本。建议使用 v1.0.0-beta.3 这样的标签格式。源码版本不代表已有可下载的程序。

检查更新需要网络，只在手动点击时执行。不上传本地工作站列表、会话或凭据，不自动安装。仓库私有、GitHub 限流或网络异常时会提示检查失败，局域网查询仍可独立使用。升级前请从托盘退出旧版。

## Beta 4 · 紧凑卡片和拖动排序

默认窗口调整至 1090 × 680 逻辑像素，宽度不足时折叠导航文字。按住卡片标题栏，拖到目标卡片上松开即可移动到该位置，按 Esc 取消。搜索和筛选时只调整可见工作站之间的顺序，隐藏项保留原位。顺序同步到列表视图、管理页和导出的 JSON，单纯排序不会重新查询全部工作站。

“检查更新”会分别访问 api.github.com 的发行版列表与 raw.githubusercontent.com 上的源码版本。HTTP 403/429 提示会依据响应头区分普通拒绝访问和额度耗尽，在服务器提供有效等待时间时显示重试建议。未核实发行版时，源码版本只作参考，不能据此判断是否已有更新包。更新前请从系统托盘退出旧版。

## Beta 5 · 会话名额

默认按在线会话数判断，断开会话单独显示。0 人在线且 4 个会话已断开时，默认显示空闲。某台机器如需计入断开会话，请在编辑窗口打开对应开关。已有配置默认关闭，清单导入、导出保留该选项。状态筛选、进度条、连接提示和空闲提醒使用同一规则。过渡状态和查询异常仍谨慎处理。

[查看 Windows 发行版](https://github.com/shicp-pixel/SimDesk/releases)。测试版本标记为 Pre-release，下载 win64.zip 并核对同名 .sha256 文件，解压前请先从系统托盘退出旧版。历史版本由对应提交重新构建，文件哈希可能与早期本地交叉编译包不同。
