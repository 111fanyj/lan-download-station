# LAN Download Station

局域网高速文件分发站：桌面端选择文件或文件夹即可开启局域网 HTTP 服务，手机、平板与其他电脑通过浏览器或扫码即可高速浏览与断点续传下载。

## 技术栈

- **桌面壳**：Tauri 2
- **后端服务**：Rust + Tokio + Axum
- **数据存储**：SQLite (`rusqlite` bundled)
- **前端界面**：React + TypeScript + Vite + Zustand

## 开发命令

```bash
# 安装前端依赖
pnpm install

# 启动桌面端开发模式
pnpm tauri dev

# 运行 Rust 单元测试与集成测试
cargo test --manifest-path src-tauri/Cargo.toml

# 构建生产包
pnpm tauri build
```

## 文档

- [技术与产品方案](PLAN.md)
- [HTTP 与传输协议](docs/protocol.md)
- [安全设计规范](docs/security.md)
- [跨平台打包与发布](docs/packaging.md)
