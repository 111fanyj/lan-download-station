# 跨平台打包与发布说明

## 1. Windows (10 19041+ / 11)

- **安装器**：NSIS 安装包为主，MSI 作为企业分发补充。
- **WebView2**：优先 Evergreen Bootstrapper，按需提供离线 Fixed Runtime。
- **防火墙提示**：Windows 默认将新 Wi-Fi 归类为“公用网络”，可能静默拦截入站端口；应用首次监听及网络诊断面板需提供明确引导。
- **路径兼容**：支持长路径、中文、空格与 emoji；拒绝 UNC/ADS 路径穿透。

## 2. macOS (12+)

- **分发形态**：Universal DMG（Apple Silicon + Intel），采用 Developer ID 签名 + Hardened Runtime + 公证（Notarization）。
- **权限模型**：DMG 分发不强制开启 Mac App Sandbox，避免应用重启后持久化分享路径因缺少 Security-Scoped Bookmarks 而失效。

## 3. Linux (Ubuntu 22.04+ / Fedora)

- **分发形态**：AppImage 为主，补充 `.deb` / `.rpm`。
- **运行依赖**：依赖系统 `WebKitGTK`（如 `libwebkit2gtk-4.1`）。
- **Wayland/Nvidia 兼容**：若在部分 Nvidia + Wayland 环境出现 WebView 黑屏，可在启动环境设置 `WEBKIT_DISABLE_DMABUF_RENDERER=1`。
