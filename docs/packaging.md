# 跨平台打包与发布说明

## 0. Node 前端依赖与 Yarn 流程

- 包管理器固定为 Yarn Classic 1.22.22，版本声明在根目录 `package.json` 的 `packageManager` 字段。
- 打包流程以 `yarn.lock` 为准；请勿在同一工作区混用 npm、pnpm 和 Yarn 安装依赖。
- 本地和 CI 均使用冻结锁文件安装：`yarn install --frozen-lockfile`。
- 前端构建：`yarn build`（执行 `tsc && vite build`，产物写入 `dist/`）。
- 桌面端开发：`yarn desktop:dev`。
- 生产打包：`yarn package`（执行 `tauri build`，Tauri 会先调用 `yarn build`）。
- 调试打包：`yarn package:debug`（执行 `tauri build --debug`）。
- 打包产物位于 `src-tauri/target/release/bundle/` 或调试目录 `src-tauri/target/debug/bundle/`。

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
