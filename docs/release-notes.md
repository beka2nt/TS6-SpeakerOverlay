## v1.8.2

- 连接页和悬浮窗可提示 Windows 保留的 TCP 端口，并区分手动端口与自动模式记忆的端口。
- 中文设置内嵌小米 MiSans，正文调至 14，启用 ClearType 和 Windows 11 原生圆角。
- The overlay and Connection page now identify Windows-reserved ports and distinguish manual settings from remembered ports.
- Settings use ClearType, larger body text and native Windows 11 corners. Chinese settings include Xiaomi MiSans.

## v1.8.1

### 中文

- 设置入口移到左侧，提供带独立图标的「悬浮窗」「连接」「通知」「应用」「关于」。
- 悬浮窗首屏集中显示常用外观、缩放、快速定位和实时预览。连接页直接显示端口设置与重新检测。
- 「关于」集中显示版本、更新检查和下载。语言下拉框为七种语言显示对应国旗及原生名称。

### English

- Settings have five sidebar sections with distinct icons. Common overlay controls and live preview are on the first page. Port controls and re-detection are visible on the Connection page.
- About contains version and update controls. The sidebar language selector displays flags alongside all seven native language names.

983 项离线回归通过。 / 983 offline regression checks passed.

## v1.8.0 — 悬浮窗动效与交互升级、设置预览重制与底层稳定性加固 / Visual polish, HUD layout & stability overhaul

### 中文

- **悬浮窗视觉与 HUD 能力升级**：
  - 说话声量条升级为 24fps 低耗呼吸律动，通知气泡新增入场微移与平滑淡出收起并限制最多同时显示 4 条。
  - 新增**仅头像横排布局**，适配顶部/底部居中游戏 HUD；头像首字母字号随头像尺寸自适应，并优化本地高清头像解码缩放。
  - 新增**说话者置顶排序**（正在发言与最近发言优先）与**最大显示人数**上限控制（超出时显示 `+N` 成员折叠徽标，发言中成员优先保留）。
  - 悬浮窗窗口自动隐藏于 `Alt+Tab` 切换列表，并在锁定穿透态叠加防抢焦标志（`WS_EX_NOACTIVATE`）。
- **设置与日志界面美化与交互提升**：
  - 右侧实时预览重制为**双成员真实同步预览**（1 位说话高亮 + 1 位静默闭麦），实时响应亮灯边框/底色、列表间距、横排仅头像、只显示说话者与对齐设置。
  - 预设颜色按钮新增选中态高亮外环；成员名字字体下拉列表直接预览目标字体样式（`Aa 示`）；设置窗口居中显示且支持 `Esc` 快捷关闭。
  - 日志查看器新增实时关键词搜索过滤与“已复制”按钮反馈，同样支持 `Esc` 关闭。
- **游戏内全局快捷键与连接/底层加固**：
  - 新增可选**全局快捷键**（`Ctrl+Alt+L` 切换锁定/鼠标穿透，`Ctrl+Alt+H` 显隐悬浮窗），无需切出游戏即可操控，热键冲突时友好提示。
  - 监听 TeamSpeak 主动断开服务器事件（`connectStatusChanged status=0`），即时清理断开服务器的旧名单；增强多 TeamSpeak 进程场景下的端口发现容错，并将归属校验移出 UI 线程。
  - 修复 `Ctrl+L` 重复绑定及重置设置后托盘状态不同步的问题；配置保存升级为 250ms 防抖 + 线程安全写入 + 退出刷盘；缓存并冻结画刷/阴影资源；修复 `User.NameColor` 极端哈希溢出、定时取消令牌释放与属性更新布尔解析容错。
  - 补齐 7 种语言全部 155 项翻译（清理残留硬编码与冗余旧键），CI 工作流支持 PR/push 自动回归测试。

### English

- **Overlay visuals & HUD upgrades**:
  - Animated speaking voice bars (24fps low-CPU pulse), smooth toast slide/fade-out with a 4-item cap, adaptive avatar initials sizing, and high-quality decoded avatar caching.
  - Added **Horizontal avatar-only row** for top/bottom HUDs, **Prioritize active speakers** sorting, and **Maximum visible members** capping with a `+N` overflow badge while keeping active speakers visible.
  - Overlay stays hidden from `Alt+Tab` (`WS_EX_TOOLWINDOW`) and avoids stealing game focus when locked (`WS_EX_NOACTIVATE`).
- **Settings & log viewer polish**:
  - Upgraded the live preview rail to a **two-member live preview** (speaking + silent muted) reflecting talking borders/surface tint, spacing, horizontal avatar mode, speaker-only mode, and alignment.
  - Added active ring indicator on color swatches, inline font preview (`Aa 示`) in the font dropdown, `CenterScreen` startup, and `Esc` to close both Settings and Log Viewer.
  - Added live keyword search and temporary "Copied" feedback in the Log Viewer.
- **Global hotkeys & reliability hardening**:
  - Added optional **global in-game hotkeys** (`Ctrl+Alt+L` lock/click-through toggle, `Ctrl+Alt+H` show/hide) with conflict detection.
  - Handled TS6 server disconnect status (`status=0`) to clear stale rosters immediately; moved TeamSpeak ownership verification off the UI thread; hardened multi-process discovery and boolean property parsing.
  - Fixed `Ctrl+L`/reset tray desynchronization, added debounced thread-safe config saving with exit flush, cached frozen brushes/effects, fixed `User.NameColor` `int.MinValue` hash overflow and talk-timer CTS cleanup.
  - Synchronized all 7 languages (155 keys each, zero missing/unused keys) and enabled push/PR automated regression testing in GitHub Actions.

## v1.7.6 — 自动端口识别与连接修复 / Port discovery and connection fixes

### 中文

- 自动识别本机 TeamSpeak 远程应用端口，收到有效名单后记忆端口。连接中断后约每 5 秒重试。手动端口或模式更改立即生效。
- 自动识别只使用当前 Windows 会话中可验证为官方签名的 TeamSpeak 监听。端口有歧义时，使用设置中的手动端口。
- 修复先开悬浮窗再加入服务器时一直等待的问题。进服后会自动重新获取频道名单。
- 断线时点击“刷新状态”或“重新检测”会建立新连接。已连接但刷新连续两次未收到回复时也会重连。
- 托盘左键单击切换拖动与鼠标穿透，双击打开或唤回同一个设置窗口。检查更新入口位于设置页。
- 包含 v1.7.3–v1.7.5 的界面精修、成员名字字体和字号、字体搜索，以及静默连接心跳修复。

### English

- Discover and remember TeamSpeak’s local Remote Apps port. Retry after a lost connection and apply manual port or mode changes immediately.
- Automatic detection uses verified TeamSpeak listeners in the current Windows session. Use a manual port when detection finds multiple possible listeners.
- Fetch the channel roster automatically when you join a server after the overlay has started. Refresh reconnects when disconnected or after two unanswered roster requests.
- Single-click the tray icon to toggle dragging and click-through. Double-click to open or focus one settings window. Check for updates from Settings.
- Includes the UI refinements, member-name fonts and font search, and WebSocket heartbeat fix from v1.7.3–v1.7.5.

797 项离线回归检查通过。Windows x64 自包含 EXE。升级时请先从托盘退出旧版。

797 offline regression checks passed. The Windows x64 EXE is self-contained. Exit the old version from the tray before upgrading.

## v1.7.5 — 字体搜索 / Font search

- 保留原字体下拉框，在字体标签旁增加搜索框，支持中英文名字、部分名称和不区分大小写筛选。
- 搜索不会改变已应用字体；当前字体始终保留，无匹配时显示提示，清除按钮可恢复完整列表。
- 搜索文字只用于当前界面，不写入配置；选中搜索结果后，预览和浮窗名字即时更新。
- Keep the font dropdown and add search by localized or English family names. Preserve the applied font, show a no-match hint, and clear the query without resetting preferences.
- 包含 v1.7.4 的连接修复，本次不再修改连接逻辑。
- 验证：624 项完整回归检查通过，包括中英文匹配、搜索结果选择、无匹配保留字体、清除搜索及搜索状态下恢复默认。

## v1.7.4 — 名字字体与连接修复 / Name fonts and connection fix

- 在显示外观中新增成员名字字体选择与字号输入框，支持本机字体、10–36 字号和即时预览；保留滑块，设置自动保存。
- 字体仅应用到悬浮窗成员名字，不改变设置、状态提示或头像文字；旧配置继续沿用原字体回退与字号。
- 修复 5 秒没有说话或频道事件就主动断线的问题。取消应用消息静默超时，改用 20 秒 WebSocket 心跳与 10 秒响应超时检测失效连接。
- 真正断开或连接失败后保留 5 秒自动重试；断线日志新增端口、断线类型、关闭状态与异常详情，认证错误仅记录状态码，不记录原始授权消息或密钥。
- Add an installed-font selector and numeric 10–36 size field for member names, with live preview and saved preferences.
- Stop reconnecting solely because the channel is silent. Use protocol-level PING/PONG and retain automatic retries after real failures, with more specific diagnostics.
- 真实 TeamSpeak 连接需用户启动后验证；回归测试使用隔离的本机模拟服务，不读取真实授权密钥。
- 验证：616 项完整回归通过；包含 32 秒静默与心跳窗口、真实关闭后的重连、字体输入校验及实际浮窗绑定。

## v1.7.3 — 小范围界面精修 / Focused UI polish

- 保留浅色风格和五类设置，压缩设置页顶部与页脚留白，让首屏显示更多常用选项。
- 深化按钮与数值文字的绿色，提高文字对比度；统一间距、说明文字、圆角和键盘焦点。
- 设置与日志窗口使用共享样式。日志工具栏支持窄窗口换行，筛选状态更明确。
- 托盘统一浅灰配色、图标线宽和菜单密度，保留现有功能、语音亮灯与七种语言。
- Keep the light theme, five settings categories and all existing behavior. Refine spacing, text contrast and shared window styles; wrap log actions in narrow windows and unify tray styling.
- 本次不修改 TeamSpeak 连接或重连逻辑 / TeamSpeak connection behavior is unchanged.
- 验证：586 项离线回归检查通过，含七语言、共享样式、对比度与日志操作 / 586 offline checks passed.
- 设计流程参考 [unslop](https://github.com/heydamir/unslop)，Damir Sokolovsky / @heydamir，CC BY 4.0；适配原生 WPF/WinForms。

## v1.7.2 — 设置分类优化 / Organized settings

- 设置重组为显示外观、排列定位、进出通知、连接服务器、应用与日志五个分类，默认打开常用外观设置。
- 将只显示说话者与显示模式放在一起；列表间距和整体缩放归入定位；通知总开关与服务器/频道选项集中显示。
- 服务器选择、远程应用端口、连接状态和刷新统一放在连接分类；启动方式、更新、日志集中在应用分类。
- 顶部保留固定语言入口，右侧仅保留实时预览与自动保存说明。每个分类保留独立滚动位置，切换分类和语言不重置设置。
- 为七种语言补齐分类标题与说明，支持长文本换行和键盘焦点提示；将自动保存后的关闭按钮改为“完成”。
- Organize settings into Display & appearance, Layout & position, Notifications, Connection, and App & logs. Each category retains its scroll position and live preferences.
- Keep language selection fixed at the top and reserve the right rail for preview only. Localize category labels and help text in all seven languages.

**验证 / Validation:** 467 项本地回归检查通过，涵盖七种语言的分类导航、控件归属、通知依赖、颜色预设、刷新动作及独立滚动；不连接 TeamSpeak。467 local regression checks passed without connecting to TeamSpeak.

## v1.7.1 — Shift 锁轴修复 / Shift axis-lock fix

- 拖动期间直接读取左右 Shift 的实时按下状态，不再依赖悬浮窗的键盘焦点；鼠标静止时仍检测松键。
- 按下或松开 Shift 时，以窗口当前位置重新建立拖动起点，忽略锁轴期间积累的垂直方向偏移。
- 修复靠近边缘松键时的额外吸附：刚释放的轴只有实际移动后才参与吸附。
- 补充不可见真实窗口的横向、纵向、斜向输入、松键续拖与边缘吸附回归测试。
- Sample physical left/right Shift state throughout dragging, including while the pointer is stationary and the overlay lacks keyboard focus.
- Rebase from the actual window position on modifier changes; never apply accumulated perpendicular cursor offsets or snap a newly released axis before it moves.

**验证 / Validation:** 180 项本地回归检查通过，包括无键盘焦点的真实窗口拖动流程；不连接 TeamSpeak。180 local checks passed, including real-window drag-controller checks without keyboard focus. No TeamSpeak connection was opened.

## v1.7.0 — 对齐与精确定位 / Alignment and precise positioning

### 中文

- 用户列表支持顶部 Top、居中 Center、底部 Bottom。人数变化、静默成员隐藏或锁定提示切换时，居中名单保持稳定。
- 新增八方向快速定位：四角与四条边的中心。预设自动设置列表纵向与横向对齐，右侧预设将实际成员卡片靠右。
- 在悬浮窗当前屏幕的可用区域定位，避开任务栏；支持多屏负坐标和 Windows 显示缩放。
- 边缘间距可在 0–80 个逻辑像素内调整，默认 16；选中预设后修改间距立即生效。
- 新增可关闭的边缘吸附，拖动到边缘附近会保留设定间距；使用绝对鼠标位移，避免吸附引起累计漂移。
- 按住 Shift，根据首段移动方向锁定横轴或纵轴；中途按下、松开不会跳位，另一方向的精确间距保持不变。
- 手动拖动后取消预设绑定，保留对齐方式。位置、对齐、吸附与间距自动保存。
- 通知与拖动提示不再占用名单布局空间，底部对齐时提示移到顶部，避免遮挡最后一位成员。
- 新设置沿用浅色风格，提供八方向选择器与实时对齐预览，七种语言均补齐相应文本。

**验证：** 168 项本地回归检查通过，包括不可见真实窗口的定位、任务栏边界、间距调整、实际 WPF 名单对齐和原有功能；测试不连接 TeamSpeak。

**试用：** 先从托盘退出旧版，再运行新版 EXE。在“设置 → 排列与定位”选择位置与间距。Windows x64 自包含程序，无需单独安装 .NET。

### English

- Add Top, Center and Bottom member alignment. Centered lists remain stable as members leave, silent rows hide or lock hints change.
- Add eight corner/edge-center presets with automatic vertical and horizontal alignment, including right-aligned member cards.
- Target the overlay's current monitor work area, excluding the taskbar; support negative monitor coordinates and Windows display scaling.
- Add a configurable 0–80 logical-pixel edge gap (default 16), applied immediately while a preset is selected.
- Add optional edge snapping. Absolute cursor displacement avoids accumulated drift during snapping.
- Hold Shift to lock the first horizontal or vertical direction. Pressing/releasing Shift mid-drag does not jump or alter the frozen coordinate.
- Manual dragging detaches the preset while retaining alignment. Position, alignment, snapping and gap are saved.
- Keep notifications and drag guides outside list layout calculations. Move the unlocked guide above bottom-aligned members to avoid obscuring them.
- Add a light-theme eight-direction selector, live alignment preview and localized controls in all seven languages.

**Validation:** 168 local regression checks passed, including real but invisible native window positioning, work-area boundaries, gap changes, actual WPF list alignment and existing features. Fixtures do not connect to TeamSpeak.

**Try it:** Exit the previous version from the tray before running the new EXE. Open settings → Layout and position. Self-contained Windows x64 build; no separate .NET installation required.
