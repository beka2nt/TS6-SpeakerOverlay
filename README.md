# TS6 Speaker Overlay

**v2.0.1 · Rust 重构** ｜ Windows x64 ｜ [English](#english) ｜ [反馈问题](https://github.com/beka2nt/TS6-SpeakerOverlay/issues)

在游戏中查看 TeamSpeak 6 当前频道的成员和说话者。2.x 使用 Rust 和 Windows 原生 API 重构悬浮窗、设置界面和连接管理，无需安装 .NET 运行时。

[下载完整 ZIP（含 MiSans 字体）](https://github.com/beka2nt/TS6-SpeakerOverlay/releases/download/v2.0.1/TS6-SpeakerOverlay-v2.0.1.zip) · [下载单文件 EXE](https://github.com/beka2nt/TS6-SpeakerOverlay/releases/download/v2.0.1/TS6-SpeakerOverlay.exe) · [版本说明](https://github.com/beka2nt/TS6-SpeakerOverlay/releases/tag/v2.0.1)

## v2.0.1 · 实时音量柱与边缘平滑

- 说话时，三根音量柱根据 TeamSpeak 音频会话的实时峰值起伏，以不同速度上升和回落。
- 自己说话时使用 TeamSpeak 麦克风会话的峰值。其他成员使用 TeamSpeak 播放会话的峰值，多人同时发言时共用混合音量。
- 没有可用读数时显示静态短柱。演示模式保留模拟动画。程序不录音，不保存音频。
- 改进头像圆边、昵称和通知文字的抗锯齿效果，仅对有内容的区域进行自适应超采样。

从 2.0.0 升级时，先从托盘退出旧版，再解压 ZIP 并启动新程序。原有 Rust 配置和授权可以沿用。完整 ZIP 含 MiSans 字体，单文件 EXE 可使用系统字体。

## 第一次使用

1. 退出旧版悬浮窗。将完整 ZIP 解压到固定目录，保留同级的 `fonts` 文件夹，运行 `TS6-SpeakerOverlay.exe`。单文件版可使用系统字体。
2. 在 TeamSpeak 左上角的搜索框输入服务器地址，按 Enter，双击加入语音频道。
3. 在 TeamSpeak 的「设置 → 远程应用程序」打开全局开关，允许 TS6 Speaker Overlay Rust 的授权请求。无需开启局域网访问。
4. 请频道里的朋友说话，确认悬浮窗显示发言状态。若未连接，在悬浮窗「连接」页重新检测或核对手动端口。

首次启动会显示五步图文教学。以后可从「设置 → 关于 → 连接教学」重看。

## 日常操作

| 操作 | 功能 |
| --- | --- |
| 单击托盘图标 | 切换可拖动和锁定穿透 |
| 双击托盘图标 | 打开设置 |
| 右击托盘图标 | 查看状态、刷新、显隐或退出 |
| 设置 → 悬浮窗 | 调整头像、说话者过滤、字体、背景颜色、透明度与定位 |
| 设置 → 应用 | 选择白天、黑夜、跟随系统，配置开机启动和全局快捷键 |
| 设置 → 关于 | 重看教学或检查更新 |

## 从 1.x 升级

Rust 版使用独立目录 `%LOCALAPPDATA%\TS6-SpeakerOverlay-Rust` 存放设置、日志和受 Windows DPAPI 保护的授权信息。升级后需重新配置并授权。建议先关闭旧版自启动，避免两个悬浮窗同时运行。

[1.8.2 下载](https://github.com/beka2nt/TS6-SpeakerOverlay/releases/tag/v1.8.2) · [1.x 使用说明](https://github.com/beka2nt/TS6-SpeakerOverlay/blob/v1.8.2/README.md)

## 开发

2.x 源码和打包脚本位于 [rust/](rust/)，请先进入该目录，再按 [构建与验证说明](rust/README.md) 操作。仓库根目录的 .NET 解决方案保留用于 1.x 维护。

## English

**v2.0.1 · Native Rust overlay for Windows x64.** It shows TeamSpeak 6 channel members and active speakers without requiring a .NET runtime.

Version 2.0.1 smooths avatar and text edges. The bars follow TeamSpeak session peaks. Your own voice uses the microphone session, while remote speakers share the mixed playback level. No audio is recorded. The bars stay short when readings are unavailable.

[Download the ZIP](https://github.com/beka2nt/TS6-SpeakerOverlay/releases/download/v2.0.1/TS6-SpeakerOverlay-v2.0.1.zip), extract it with the fonts folder and run the EXE. Exit any older instance first. Join a voice channel, enable Remote Apps in TeamSpeak and approve TS6 Speaker Overlay Rust. Version 2 uses separate settings and requires a new authorization. Double-click the tray icon for settings. Replay the connection guide under About.
