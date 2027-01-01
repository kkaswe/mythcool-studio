<img src="icons/128.png" width="68" height="68" align="right" alt="MythCool Studio">

# MythCool Studio 1.3.0

**[下载 Windows x64 便携版 · 1.3.0（15.2 MiB）](https://github.com/kkaswe/mythcool-studio/releases/download/v1.3.0/MythCool-Studio-v1.3.0-Windows-x64.zip)**　[SHA-256 校验清单](https://github.com/kkaswe/mythcool-studio/releases/download/v1.3.0/MythCool-v1.3.0-SHA256SUMS.txt)　[发行说明](https://github.com/kkaswe/mythcool-studio/releases/tag/v1.3.0)　[备用下载](https://github.com/kkaswe/mythcool-studio/tree/windows-v1.3.0)　[历史版本](https://github.com/kkaswe/mythcool-studio/releases)

在 Windows 上独立控制两块 Myth.Cool USB 屏幕。可以分屏编排播放列表、预览画面、叠加实时读数，也能从托盘或命令行开关屏幕。

这是非官方开源项目。设备通信、播放和渲染使用 Rust，桌面界面使用 Tauri 2 与 WebView2。运行时无需 Harness、Node.js 或额外的网页服务。

| 设备 | 编辑尺寸 | 支持的功能 |
| --- | --- | --- |
| MCVKC03 大屏 | 960 × 360 横屏 | 输出转换为 360 × 960，两侧浮窗按视频留白自动适配 |
| MCVKA08 小屏 | 320 × 240 | 独立播放列表、紧凑监控布局和单独的视频电源回执 |

## 快速开始

完整解压到可写的新文件夹，双击 `MythCool-Rust.exe`。选中大屏或小屏，点击「动态预览」即可离线试播。便携版内含解码器和可选的 CPU 测温组件，无需编译。升级前请备份旧版的 `media` 和 `data` 目录。

便携版已内置大屏《暮色山海》和小屏《极光湖畔》。两段视频均为 8 秒无声循环，每秒 12 帧。[单独下载两段原创视频（2.4 MiB）](https://github.com/kkaswe/mythcool-studio/releases/download/v1.3.0/MythCool-Studio-v1.3.0-Original-Videos.zip)

- Windows 10/11 x64 需要 WebView2。推流需已有的兼容 USB 驱动和系统目录中的 `libusb0.dll`。
- 点窗口关闭按钮会收进托盘，继续播放。用 `MythCool-Rust.exe --tray --play all` 可在后台播放已保存的双屏列表。
- CPU 温度需 .NET Framework 4.8.1。手动连接时会单独请求管理员授权加载 HAWK 驱动。
- 主程序未签名，下载后请核对 SHA-256。公开包不含厂商素材、厂商客户端或个人设置。

本版使用独立的 [FFmpeg](https://ffmpeg.org/) 8.1.4 命令行程序，按 GPL 第 2 版或后续版本分发。[下载对应源码及构建脚本](https://github.com/kkaswe/mythcool-studio/releases/download/v1.3.0/FFmpeg-8.1.4-MythCool-build-sources.zip)。

## 按屏挑选官方素材

1. 在「素材中心」打开「官方素材」，选择大屏 960 × 360 或小屏 320 × 240。两个屏幕分别记录勾选项和下载状态。
2. 选「视频」「实时表盘」或「表盘样图」。可以按名称或编号搜索，打开「仅未下载」隐藏本屏已有的内容。打开目录、切换屏幕和勾选都可离线完成。
3. 可选「联网预览」查看缩略图，也可以直接点「下载已选」。可先给两块屏幕分别勾选，再一次下载。相同素材会按目标屏幕分别适配。下载不会改动当前播放或推送到设备。
4. 回到素材中心预览下载结果，按需加入播放列表或应用到设备。视频和实时表盘在 `media/官方素材` 下按型号和分辨率存放。表盘样图在本机图鉴中按屏显示。

| 分类 | 1.3.0 可选内容 |
| --- | --- |
| 视频 | 6 段。按目标尺寸等比缩放、补边，转为 12 帧/秒的无声视频。大屏可在侧边留白显示监控 |
| 实时表盘 | 10 款。使用官方背景和本程序的实时监控布局，小屏默认显示 CPU 使用率与温度 |
| 表盘样图 | 32 套官方静态示意图。图中数字不会刷新。需要登录取得的原版动态皮肤可从「本机与更新」导入已有资源 |

素材来自 [Myth.Cool 官方下载页](https://myth.cool/cn/download.html) 对应的发行文件。目录随程序提供，未接入厂商账号服务。官方将这些文件压在同一个数据段内，首次预览或下载会用 HTTPS 范围请求读取约 **20.1 MiB**，只选一项也要读取这段数据。同一次打开窗口时两屏共用内存缓存，关闭后释放。已有项目会跳过。

程序校验数据范围、长度及解压前后的 SHA-256，只处理已核验的版本，不运行厂商安装程序。如果官方地址不再提供匹配版本，下载将停止并提示原因，已保存的素材仍可离线使用。

命令行用 `official-list --screen large --json` 或 `official-list --screen small --json` 离线列出编号。下方命令示例中的 `official-download` 会联网下载指定屏幕的所选项目。

## 从源码构建

公开仓库提供程序源码、图标、构建脚本和测试。**首次构建得到空素材库**。准备好 FFmpeg 后，可以在「官方素材」中按屏下载，也可以导入自己的图片、视频或本机已有的表盘。厂商软件、媒体包、解码器、驱动和个人设置均未随源码发布。

### 1. 编译

在 Windows x64 上准备稳定版 Rust MSVC 工具链、Visual Studio C++ Build Tools、Windows SDK、PowerShell 7 和 WebView2 Runtime。构建托盘组件还需要 .NET Framework 的 C# 编译器。

在普通权限的 PowerShell 7 中运行以下命令。首次构建需要下载 Cargo.lock 锁定的依赖。

```powershell
git clone https://github.com/kkaswe/mythcool-studio.git
Set-Location mythcool-studio
.\build-release.ps1 -SkipOfflineBundle
```

脚本会先运行 Rust 测试，再生成 `release\`。如果已有同名目录，请用 `-Destination` 指定一个尚不存在的输出目录。已经缓存好依赖时可加 `-Offline`。

### 2. 添加本地媒体

视频、动图、图片导入和预览需要 Windows x64 的 FFmpeg。将可信来源的独立版 `ffmpeg.exe` 放到 `release\bin\ffmpeg.exe`，也可在构建时通过 `-Ffmpeg` 传入完整路径。

双击 `release\启动双屏.cmd`，进入「素材中心」，先选屏幕，再点「导入文件」。加入列表后可以在电脑上预览。选择「应用」或推送到指定屏幕才会切换硬件画面。

### 3. 连接设备

使用已有的兼容 USB 驱动。推流依赖系统目录中的 `libusb0.dll`。程序不安装 USB 驱动。推送前请从托盘正常退出其他正在控制同一块屏幕的程序，以免争用 USB 接口。

以下命令在 `release\` 下运行。检查素材库不需要连接设备。

```powershell
Set-Location release
.\MythCool-Rust.exe library --json | ConvertFrom-Json
.\MythCool-Rust.exe status --json | ConvertFrom-Json
```

## 按需启用的功能

| 功能 | 使用条件 |
| --- | --- |
| CPU 温度 | 额外构建采集组件，连接时由 Windows 单独请求权限 |
| 官方素材 | 直接运行主程序即可选取视频、实时表盘或表盘样图。视频和实时表盘需要 FFmpeg |
| 联网检查 | 使用启动脚本打开控制台，主动点击「检查更新」，新版下载还需要单独勾选 |
| 自动开关 | 使用两条已有的 Windows 计划任务。全新安装不会自行创建任务 |
| 离线素材恢复 | 仅限手中已有与本版校验值匹配的本机整合包。普通源码构建不需要它 |

### 编译 CPU 采集组件

在仓库根目录执行。可选采集组件需要 .NET Framework 4.8.1，建议用 Visual Studio 的 Roslyn 编译器。下例使用 Visual Studio 2022 Build Tools 的常见安装位置，请按本机实际位置调整。

```powershell
$compiler = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\2022\BuildTools\MSBuild\Current\Bin\Roslyn\csc.exe'
$cache = Join-Path $env:LOCALAPPDATA 'MythCoolStudio\cpu-cache'
.\build-release.ps1 -CpuCache $cache -CpuCompiler $compiler -SkipOfflineBundle -Destination .\release-cpu
```

脚本根据 `tools/cpu-packages.json` 下载或复用锁定的 NuGet 包，并核对 SHA-256。使用 `-Offline` 时需先准备好缓存。构建会把采集程序校验值写入 `tools/cpu-helper.sha256`，再编译主程序。这个文件可能因本机编译器不同而改变。构建本身不会加载驱动。

### 验证与排错

从仓库根目录运行离线逻辑测试和 Windows 诊断脚本测试。

```powershell
cargo test --locked --workspace --release
.\tests\check-displays.ps1
```

运行目录中的 `检查双屏.cmd` 用于检查本机实际设备。提交问题时请先去除用户名、设备序列号和个人文件路径，不要上传 `data\` 目录。

---

## 低占用播放

左键点深蓝底绿色双屏图标打开控制台。右键可开屏、关屏或退出。Windows 拒绝原生图标时，现有 PowerShell 7 启动器会负责显示同一个图标，收到系统回执后才进入托盘模式。此时 Windows 任务栏设置的条目名是「PowerShell 7」，可通过双屏图案辨认。两个入口都失败时会保留主窗口。

用普通权限运行 `.\Start-Studio.ps1 -Tray -Play all -Cpu` 可在托盘播放两份已保存的列表。Windows 可能要求确认 CPU 采集。省略 `-Cpu` 就不会请求启动采集程序。双击 `启动双屏.cmd` 或点托盘图标可打开已经在运行的控制台。

- 托盘启动时按需加载桌面界面。最小化会暂停桌面实时预览。点关闭按钮会收起窗口，若没有未保存的修改、对话框或进行中的操作，还会释放窗口。重新打开后从已保存的配置开始。硬件播放、传感器和本机定时继续工作。
- 单项循环的梵高横屏和符合条件的短屏幕版视频会先解码两个周期。逐字节一致才释放解码器并复用背景，温度、时钟及浮窗单独更新。每屏长期保存的画面缓存上限为 16 MiB。非整帧循环、超出预算、内容不一致或多项顺序播放会继续正常解码。暂停或停止时释放缓存。
- `.\MythCool-Rust.exe live --json` 的 `ui` 显示桌面窗口、托盘状态和累计预览帧数。每个播放器的 `cachedFrames` 和 `cacheBytes` 显示确认后的循环长度和占用。启动和恢复后的几秒钟内需要重新验证缓存。

## 控制台操作

建议双击 `启动双屏.cmd`。它会用普通权限的 PowerShell 7 启动控制台，定时页通过这次会话的输入输出通道向 Windows 查询两项任务。退出控制台时启动脚本同时结束。脚本只接受这两项任务的查询、时间和启用状态，不开放网络端口。直接双击 `MythCool-Rust.exe` 也可控制屏幕、播放视频和连接温度。若 Windows 不允许此入口读取任务，定时页会注明核验时间，并保留独立的 `设置定时.cmd` 入口。

命令行可用 `.\Start-Studio.ps1 -Cpu -Play all` 同时启动测温和两份已保存的播放列表。`.\Start-Studio.ps1 -Schedule` 实时查看时间和最近结果。`.\Start-Studio.ps1 -CheckUI` 进行带定时读取的隐藏界面检查。

- 双击 `MythCool-Rust.exe` 打开控制台。已在托盘运行时，再次启动会请求显示同一个窗口。点窗口关闭按钮会收回托盘，右键托盘可开关屏幕或退出。
- 点击刷新查看在线设备。电源命令按屏幕型号、时序和设备标识选择目标。同型号有多个设备时跳过这个型号。只接一块屏幕时，全部开关仍可操作已识别的那块。
- 小屏 MCVKA08 的画面为 320 × 240。关屏时会发出单独的视频关闭指令，并读取设备完成标志。大屏 MCVKC03 按 960 × 360 编辑，推送时转换为 360 × 960。回执和屏闸状态只能说明设备接受了操作。
- 应用启动后只读取状态，不接管画面。官方客户端仍在运行时可以同步、预览和开关屏幕。推流前请从托盘正常退出其他屏幕程序，避免竞争同一个 USB 接口。本工具不会替你结束其他进程。
- 选中小屏或大屏，在「素材中心」中添加文件。支持常见视频、GIF 和静态图片。可以调整顺序、单项循环、停留时间、裁剪、旋转、帧率和叠加样式。两块屏幕的播放列表独立保存。
- 点击「动态预览」在电脑上试播，确认后再使用「推送到小屏」或「推送到大屏」。推流需要本机已有的兼容 USB 驱动和 `libusb0.dll`。工具不安装驱动。停止推送和关闭屏幕是两项操作。
- 监控页提供 CPU、GPU 和内存使用率，以及 CPU、GPU 温度的 60 秒曲线。未取得的读数显示 `--`。浮窗支持 CPU 温度、显卡频率、风扇、上下行、磁盘读写等 14 个指标。

## 连接 CPU 温度

在「硬件监控」点「连接 CPU 温度」并确认系统授权。主程序保持普通权限，单独的 `cpu\MythCool-Cpu.exe` 使用 LibreHardwareMonitor 的 CPU 模块和 HAWK。主程序会先核验采集程序的 SHA-256。采集程序通过本机共享内存每秒发布一次当前读数。Ryzen 优先取 Core (Tctl/Tdie)，过期、零值和越界数据不参与显示。AMD ADL 若返回有效 CPU 读数，可独立提供读数。

点「停止采集」或从托盘退出控制台即可释放采集程序和驱动。关掉窗口只会收起到托盘，保持播放和采集。普通启动、计划开关屏和界面自检均不会请求管理员权限。重新打开时可手动连接，或显式使用 `--cpu`。程序不会新增登录启动项。温度组件需要 Windows x64 和 .NET Framework 4.8.1，依赖版本、源代码地址与许可见 `cpu\CPU-NOTICES.txt`。

## 大屏视频和小屏视频

「素材中心」按 MCVKC03 和 MCVKA08 分屏展示。先选择目标屏幕，再预览、编辑草稿、保存到本地或应用到设备。

- 新导入的视频只属于所选屏幕。需要两屏使用时，可在另一屏再次导入同一文件，程序共用一份原片。普通图片和 GIF 可在两屏选用。
- 屏幕专用版本存在并通过校验时，可在「视频来源」中切换「屏幕版」和「原片」。没有对应版本时使用原片实时适配，绝不会自动选择另一块屏幕的版本。
- 向下箭头将素材保存到 `data/已保存/<型号>_<尺寸>`。已有的专用视频按原始字节复制，壁纸和样图等比适配。重复保存相同内容会复用副本。保存文件不会开始推流。

## 大屏视频与浮窗

控制台选中 MCVKC03 后，右侧「视频设置」负责来源、适配、旋转和帧率，「大屏浮窗」负责样式、大小、位置和读数。浮窗只使用视频、GIF 两侧的空白或柔化背景，主画面像素不参与合成。播放列表每切换一次素材都会重新计算可用宽度。

- 大屏视频默认双侧显示，大小为 85%，可单独调到 70% 至 115%。可选左侧、双侧、右侧和上、中、下对齐。边缘较窄或条目较多时自动缩小。单独的时钟可选左侧或右侧。
- 如果原片铺满、拉伸、旋转之后没有足够的横向空间，程序会隐藏浮窗，视频保持原设置。要显示两侧浮窗，可在「视频设置」切到「完整显示」。原生超宽片即使完整显示也可能没有余量。静态图片仍可使用原有表盘布局。
- 改变浮窗时会实时预览，点「保存设置」保留更改。仅改浮窗和监控项目时，正在播放的视频会继续播放。调整视频来源、缩放、方向、帧率或列表后，保存时会重新加载相应视频。
- 两屏最多选择 14 项。可点「基础 4 项」「常用 8 项」「仅可用」或「全部 14 项」。仅可用按点击时的读数选取，零转速也计为有效值。没有读数显示为 --。超过四项时小屏也会自动紧凑排列。大屏的浮窗位置和缩放在复制画面时保留。
- 紧凑读数中 USED 与 FREE 的 G 表示 GiB，读写与网速的 K/s、M/s、G/s 分别表示 KiB/s、MiB/s、GiB/s。TIME 是开机累计的小时与分钟。MHz 和 RPM 分别表示显卡频率和风扇转速。

## 大屏找不到时

双击同目录的 `检查双屏.cmd`。工具读取两块屏的开关状态，统计 Windows 中正常的视频、控制和触控接口，并列出官方程序本次运行日志中识别过的型号和时间。它不会开关屏幕、复位 USB、改写配置或安装驱动。诊断输出不包含设备序列号。用命令行运行 `.\CheckDisplays.ps1 -AsJson` 可获取相同的检查结果。

- 控制台显示两块屏在线、两个视频接口正常时，先选中「大屏 MCVKC03」查看预览。显示“已关闭”表示设备仍可读取。预览和开关回读不能证明实屏画面正常。
- 只有触控正常时，显示接口仍可能离线。若 Windows 对原屏幕端口报错 43，请保存工作、正常关机并断开主机电源，等指示灯熄灭后重新通电复查。若仍有故障，可在断电后检查屏幕供电与 USB 连接。参见[微软 USB 识别故障说明](https://learn.microsoft.com/en-us/windows-hardware/drivers/usbcon/case-study--troubleshooting-an-unknown-usb-device-by-using-etw-and-netmon)与[本机微星主板安全说明](https://download.msi.com/archive/mnu_exe/mb/MPGB850EDGETIWIFI_English.pdf#page=5)。
- 当控制台尚未读到型号，但 Windows 的两个接口均已恢复时，点击「重新检测屏幕」。官方程序的记录只能证明它在所列时间识别过设备。

## 官方资源与本地表盘

素材中心会根据本地文件显示视频、壁纸、表盘样图、监控示例和组件。样图中的数字是静态示意。28、31、32 号表盘有对应的本地组合逻辑，需要先具备相应的可用原始素材和图层。

「打开官方客户端」尝试从 Windows 登记的 Myth.Cool 安装信息定位程序。没有安装登记时请使用开始菜单。本工具不提供厂商账号、商店、灯光、风扇控制或固件升级。

**梵高横屏**　在 31 号表盘中选择「试看本地组合」和「大屏 960 × 360」。载入并推送后，画家、画板、标签和星夜背景由本机 31 号包分层显示，使用实时传感器和本机日期时间。CPU 频率取 Windows 性能计数器，缺失的值显示为 `--`。保留实际可读的项目，用磁盘读写替代样图上的系统快捷键。普通视频仍沿用各自的浮窗。选择「只用蓝色底图」可切回普通图片，点「启用梵高横屏」可恢复。旋转 0° 时使用横屏布局，另行旋转时使用普通底图。

运行 `.\MythCool-Rust.exe dial31-preview --json` 可在 `data/previews` 生成三张原尺寸检查帧并验证 60 帧中有角色变化。该命令不推送画面。

打开「素材中心」里的「表盘」，点击 28、31 或 32 号卡片预览布局。点表盘图标可查看官方样图与原始图层。选择目标尺寸后可载入草稿。操作会保留当前播放列表并选中对应素材。保存前只在本地查看，播放或保存会写入该屏幕配置。

点「本机与更新」先扫描本机官方客户端的资源和缓存，按内容去重，勾选新增的包才会导入。点「检查更新」才会向官方发行地址发送 HEAD 请求。只有发现更新的发行包，才提供一次性的下载选项，默认不勾选。可直接点「暂不下载」。

在「本机与更新」中选择下载新版时，程序临时读取官方发行文件，核对发布者和签名后，用本机安装的 7-Zip 提取显示资源。不会运行安装程序或包内脚本。处理后清理临时安装文件，在 `data/official` 保留比对过的资源包。清单只列出包含新素材的包。需要登录的单款皮肤请先通过厂商客户端取得，再扫描本机。

## Windows 定时

定时页管理已存在的 `MythCool-Screen-Off` 和 `MythCool-Screen-On`，按 Windows 本地时间执行。没有计划任务也可以手动开关。程序不会创建登录启动项或在后台额外运行一套定时器。

如需自己配置，先把编译好的程序放在固定位置。以下示例按每天 23:00 关屏和次日 06:00 开屏设置。每个任务均在「任务计划程序」中单独设置一个每日触发器和一个启动程序操作。

| 任务名 | 每日触发 | 程序 | 参数 | 错过后补跑 |
| --- | --- | --- | --- | --- |
| `MythCool-Screen-Off` | 23:00 | `MythCool-Rust.exe` 的完整路径 | `off --scheduled 23:00 06:00` | 关闭 |
| `MythCool-Screen-On` | 06:00 | 同上 | `on --scheduled 23:00 06:00` | 开启 |

两个任务都使用当前用户的普通权限，选择「只在用户登录时运行」，关闭唤醒、随机延迟和重复触发。更改时段时请保持两条参数和触发时间一致。过时的指令会跳过。关闭控制台后，任务仍可调用同一程序开关屏幕。若要自动恢复正在播放的内容，请保留托盘播放进程。

「定时开关」显示实时读取或上次核验记录。只读时可双击同目录的 `设置定时.cmd`，核验当前两条任务、修改时间或停用它们。工具使用 PowerShell 7，以当前登录用户运行，保存前备份原始 XML 并在写入后复核。缺少原任务、权限类型变化或触发器不匹配时会停止修改。独立定时本身无需运行 PowerShell。

- 本机任务备份位于 `data/task-backups/`。需要回退时，在固定目录使用 `.\ScreenSchedule.ps1 -Restore 备份目录的数字名称`。只恢复这两条既有任务，旧版程序需仍在原位置。
- `data/power.jsonl` 记录每次开关动作。`skipped` 为 true 表示时段保护跳过，`videoCommandConfirmed` 为 true 表示已收到小屏视频开关回执。`data/settings.json` 保存列表和布局，`data/previews/` 存放自检预览。

## 命令行

在程序目录使用 PowerShell。图形子系统程序建议将输出传给 `Out-String` 或 `ConvertFrom-Json`，确保终端等待程序完成。

```powershell
.\MythCool-Rust.exe status --json | ConvertFrom-Json
.\MythCool-Rust.exe probe --json | ConvertFrom-Json
.\MythCool-Rust.exe off --screen small --json | Out-String
.\MythCool-Rust.exe on --screen all --json | Out-String
.\MythCool-Rust.exe metrics --json | ConvertFrom-Json
.\MythCool-Rust.exe live --json | ConvertFrom-Json
.\MythCool-Rust.exe export-frames --json | ConvertFrom-Json
.\MythCool-Rust.exe cpu-test --json | ConvertFrom-Json
.\MythCool-Rust.exe import --screen large "$env:USERPROFILE\Videos\clip.mp4" --json | ConvertFrom-Json
.\MythCool-Rust.exe --cpu --play all
.\MythCool-Rust.exe sync-presets --json | ConvertFrom-Json
.\MythCool-Rust.exe official-list --screen large --json | ConvertFrom-Json
.\MythCool-Rust.exe official-download --screen large video-ocean face-city sample-31 --json | ConvertFrom-Json
.\MythCool-Rust.exe library --json | ConvertFrom-Json
.\MythCool-Rust.exe videos --screen large --json | ConvertFrom-Json
.\MythCool-Rust.exe videos --screen small --json | ConvertFrom-Json
.\MythCool-Rust.exe selftest --json | ConvertFrom-Json
.\MythCool-Rust.exe --check-ui | Out-String
.\ScreenSchedule.ps1
```

`selftest` 需要有可用的素材和解码器。它会逐项校验文件并在预览目录生成两种尺寸的预览，另检查列表切换与停止。`--check-ui` 在隐藏窗口检查原生界面和素材加载，两个测试都不会向屏幕写入画面。`rebuild-thumbs` 用于重建支持透明通道的素材缩略图。`schedule --json` 在无法实时核验时返回 `live=false` 和退出码 3，若有快照会一并带回。

`live` 读取当前控制台的温度与两路实际输出状态。`--play large`、`--play small` 和 `--play all` 只在本次启动时播放已选列表。`display-test --screen all --cpu --json` 需要先退出控制台并开启屏幕，会实际向两屏写入测试帧，切换浮窗并回到已保存的首项。不会改写播放列表。`data/previews` 中的输出帧来自发送前的合成画面。

`cpu-test` 会单独请求测温授权，读取 6 次后退出。已有采集程序在运行时可直接用 `live` 读取。`import` 和界面导入使用相同的去重规则，导入视频时要指定目标屏幕。定时工具优先查询 Windows 计划任务接口，读取失败时可用 Windows ScheduledTasks 模块重新核验。同一组设置不会反复改写。

`export-frames` 只保存当前 USB 播放器已发送的画面，在 `data\previews` 中按型号分别生成 `-live.png`。这些图片用于核对排版，无法确认实际背光。USB 丢帧后会关闭当前传输，重新核验屏幕编号、EDID 和电源状态，90 秒内最多恢复 3 次。播放中的连接恢复不会重启视频解码器。`display-test` 在最后一轮主动释放一次每路连接以检查恢复，设备不会收到人为损坏的 USB 数据。

## 使用已有的本机离线包

在仓库根目录或其父目录放置已有的 `MythCool-Studio-本机整合包.zip` 后，构建脚本会自动识别与本版匹配的包。也可用 `-OfflineBundle` 指定本地文件。还原前会检查固定的 SHA-256 和包内清单，只提取媒体、数据、解码器、许可证和匹配的温度组件。自选的 `-Ffmpeg` 和 `-CpuCache` 优先。

此操作不复制使用记录、登录状态、已保存的设备配置或计划任务。仓库没有托管该压缩包。仅构建程序时可以使用 `-SkipOfflineBundle`。

## 源码结构

| 目录 | 内容 |
| --- | --- |
| `core/src` | USB 枚举、屏幕识别、设备协议和视频传输 |
| `src` | Tauri 命令、播放、监控、素材、定时与渲染 |
| `ui` | 内嵌 HTML、CSS 和 JavaScript |
| `tools` | 托盘桥接、温度采集、构建和 Windows 任务工具 |
| `tests` | Windows 设备诊断回归测试 |

## 许可与归属

源码按 [MIT 许可证](LICENSE) 发布，保留原作者署名。第三方依赖各自适用原许可。屏幕型号和厂商名称仅用于说明兼容性。厂商表盘、视频、图像、字体和客户端的权利归原权利人，使用或分发时请确认授权范围。
