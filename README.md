# Prism Dock

Windows 桌面悬浮 Dock 覆盖层：棱镜玻璃 + 弹性动画。不替换系统任务栏，不抢 Win 键，不读剪贴板，不要管理员权限。

Tauri v2（Rust + WebView2）单文件 exe，免安装。

## 使用

1. 从 Releases 下载 `PrismDock.exe`，双击运行。
2. 首次运行若被 SmartScreen 拦截：点「更多信息」→「仍要运行」（exe 未做代码签名）。
3. Dock 贴在屏幕底部；鼠标离开 2.5 秒自动隐藏，碰屏幕底边恢复。
4. 点时钟切换青瓷夜幕 / 晨雾；点最左图标或音乐胶囊打开开始面板。
5. 退出：右键系统托盘图标 → 退出 Prism Dock。关窗口只是隐藏。

## 配置

首次运行自动生成：

```
%APPDATA%\com.jesus.prismdock\config.json
```

每个应用一项：`name` 名称、`icon` 图标字符、`gradient` CSS 渐变、`path` 启动路径（exe 名、完整路径、`ms-settings:` 等 URI 均可，支持 `%USERPROFILE%` 环境变量）、`running` 是否显示运行小点。`action: "panel"` 表示打开开始面板。改完重启程序生效。

## 构建

GitHub Actions 在 windows-latest 上 `cargo build --release`，产物为免安装 exe。本地构建需要 Rust stable + WebView2（Win11 自带）。

## 已知局限（v0.1.0）

- 音乐胶囊为静态显示，未接真实播放器。
- 运行指示点为静态配置，不检测进程。
- 只定位主显示器底部；多显示器未适配。
- 透明窗口点击穿透靠 Rust 轮询光标位置切换，极端情况下可能有 50ms 级延迟。
