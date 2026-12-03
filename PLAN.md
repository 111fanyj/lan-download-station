# LAN Download Station 技术与产品方案

> 状态：方案阶段，尚未开始编码  
> 目标平台：Windows 10/11、macOS 12+、主流 Linux 桌面  
> 客户端形态：Tauri 桌面宿主 + 任意设备浏览器直接下载  
> 核心原则：零依赖运行、局域网满速、跨平台一致、默认安全、界面精致

---

## 1. 项目定位

LAN Download Station 是一个“局域网高速文件分发站”。

使用者在桌面端选择文件或文件夹后，应用启动一个仅对局域网开放的本机 HTTP 服务，并生成访问地址与二维码。手机、平板、其他电脑无需安装客户端，直接用浏览器打开地址即可浏览和下载。

它解决的是现有方案中的几个痛点：

- 微信、网盘、AirDrop/附近共享在跨平台、大文件或复杂网络下体验不稳定。
- 临时启动 `python -m http.server` 没有断点续传、分享权限、状态展示和现代界面。
- 传统共享目录配置成本高，移动端兼容性一般。
- 纯浏览器方案难以获得桌面端文件系统能力、托盘常驻、网络诊断和原生打包体验。

**不做 P2P 多节点分发。** 第一阶段的“高速”来自局域网直连、流式传输、Range 续传、合理的 socket/缓冲区参数与并发连接；后续可扩展多连接分片下载，但不引入 BT/DHT 之类的复杂度。

---

## 2. 产品体验

### 2.1 桌面端主界面

采用高质感的“控制台”布局，而不是传统文件管理器：

- 顶部状态区：运行状态、当前分享数、实时上下行速率、局域网地址、一键复制/二维码。
- 中央投放区：拖拽文件或文件夹，立即创建分享（大目录的文件数与总大小在后台异步统计并渐进更新，停止分享时取消）。
- 分享卡片：名称、文件数、总大小、访问人数、当前传输、有效期、权限、停止按钮。
- 实时传输列表：文件名、对端 IP、进度、瞬时速度、累计流量、状态。
- 底部/侧边快捷操作：打开所在目录、复制链接、查看二维码、网络诊断、传输防休眠开关。

视觉方向：

- 深色/浅色自动跟随系统，提供手动切换。
- 半透明材质卡片 + 清晰层级 + 少量强调色，不使用廉价的霓虹渐变堆叠。
- 动画只用于状态切换、速率变化和拖拽反馈，避免影响文件传输性能。
- 大屏信息密度高，小窗口仍可完整操作。
- 中文优先，预留 i18n 结构。

### 2.2 浏览器接收端

接收端是被分享者访问的页面，要求兼容性优先：

- 响应式目录页，手机、平板、桌面均可使用。
- 文件列表、大小、修改时间、类型图标、搜索和排序。
- 单文件下载、文件夹逐级浏览、批量选择与流式 ZIP 打包下载（Store 无压缩流式输出）。
- 单文件分享直达下载卡片（无需多余目录层级）；文件夹默认隐藏 `.DS_Store`、`Thumbs.db` 等系统垃圾文件。
- 图片/视频/PDF 可在浏览器内预览。
- 支持 Range 断点续传。
- 大文件下载不要求接收端安装任何客户端。
- 页面不依赖复杂前端框架运行时，服务端渲染 HTML + 少量原生 JS，降低旧浏览器和低性能设备兼容风险。

### 2.3 分享能力

- 文件夹分享：按目录浏览，访问路径与磁盘目录映射隔离。
- 多文件分享：将多个来源聚合成一个逻辑分享。
- 分享有效期：永久、1 小时、24 小时、7 天、自定义。
- 访问控制：公开、PIN、随机令牌、一次性链接。
- 只读模式：默认且第一阶段只支持读取，避免误删或覆盖。
- 下载限额：单文件码率限制、总流量限制、并发连接限制。
- 分享暂停/恢复、立即失效。
- 二维码：包含协议、主机地址、端口和访问令牌。
- 链接复制：优先使用当前选中的可用局域网 IPv4 地址。

### 2.4 后续增强

- 局域网自动发现：mDNS/Bonjour + UDP 广播，双向兼容。
- 多网卡选择：有线、Wi-Fi、虚拟网卡、VPN 明确展示并允许指定。
- 多连接分片下载：接收端或独立客户端并发 Range 下载，提高高延迟网络吞吐。
- 接收端上传：从手机向桌面端传文件，仍使用临时令牌和权限隔离。
- 剪贴板分享：复制文本/图片为临时分享。
- HTTPS：自签证书或局域网证书，用于浏览器安全上下文和隐私要求高的场景。
- 托盘常驻、开机自启、系统通知。
- 应用内更新、崩溃日志、匿名性能统计开关。

---

## 3. 技术选型

### 3.1 总体栈

| 层 | 选型 | 原因 |
|---|---|---|
| 桌面壳 | Tauri 2.x | 包体小、内存占用低、原生文件能力、成熟的多平台打包 |
| 后端 | Rust + Tokio | 高性能异步 I/O、内存安全、适合长连接和高吞吐文件流 |
| HTTP | Hyper/Axum + Tower | 成熟、可组合、流式响应、便于实现 Range 与中间件 |
| 前端 | React + TypeScript + Vite | 开发效率高、生态成熟、Tauri 官方支持好 |
| 状态管理 | Zustand | 轻量，避免 Redux 样板代码 |
| 样式 | CSS Modules + 设计令牌 | 不绑定大型 UI 框架，控制体积与视觉一致性 |
| 数据 | SQLite（rusqlite bundled） | 本机分享记录、设置、统计可迁移，避免额外运行时 |
| 序列化 | serde / serde_json | Rust 与前端通信标准方案 |
| 日志 | tracing + tracing-subscriber | 结构化日志、异步友好、便于诊断 |
| 二维码 | Rust 侧生成或前端轻量库 | 避免网络依赖，支持离线二维码 |
| 打包 | Tauri Bundler | NSIS/MSI、DMG、AppImage/deb/rpm |

### 3.2 为什么不用 Node.js 服务

现有历史实现使用 Node.js 原生 HTTP，简单可靠，但本项目希望：

- 单一可执行文件，不要求用户安装 Node.js。
- 桌面常驻时更低的内存和 CPU 开销。
- 更直接地控制 socket、文件流、并发和平台文件系统。
- 与 Tauri 的 Rust 核心共享状态，减少额外进程和 IPC 层。
- 更容易进行签名、公证、崩溃处理和原生托盘集成。

因此 HTTP 服务放在 Rust 侧，不采用“桌面壳 + 内置 Node 子进程”的方案。

---

## 4. 架构设计

```text
┌─────────────────────────────────────────────────────┐
│                    Tauri Desktop                    │
│                                                     │
│  React UI  ── Tauri Commands / Events ──  Rust Core │
│                                             │       │
│                              ┌──────────────┴────┐  │
│                              │ Share Manager     │  │
│                              │ Runtime Manager   │  │
│                              │ SQLite Store      │  │
│                              │ Network Inspector  │  │
│                              └──────────────┬────┘  │
│                                             │       │
│                                    Axum HTTP Server │
│                                    :随机高位端口     │
└─────────────────────────────────────────────┬───────┘
                                              │ LAN
                    ┌─────────────────────────┴────────────────────────┐
                    │            Phone / Tablet / PC Browser           │
                    │  Directory UI · Range Download · Preview · Auth  │
                    └──────────────────────────────────────────────────┘
```

### 4.1 进程模型

- Tauri 主进程内运行 Tokio runtime。
- Axum 服务运行在后台任务中，可启动、停止、重启。
- 文件读取使用异步文件流，不把大文件读入内存。
- UI 只负责展示和控制，不承担文件传输。
- 通过 Tauri event 向前端推送实时速率、连接数、下载进度。
- 程序退出前优雅关闭监听器、连接和数据库写入。

### 4.2 推荐目录结构

```text
lan-download-station/
├── PLAN.md
├── README.md
├── package.json
├── pnpm-lock.yaml
├── vite.config.ts
├── tsconfig.json
├── index.html
├── src/                         # React 前端
│   ├── app/
│   ├── components/
│   ├── features/
│   │   ├── dashboard/
│   │   ├── shares/
│   │   ├── transfers/
│   │   └── settings/
│   ├── lib/
│   ├── styles/
│   └── main.tsx
├── src-tauri/
│   ├── Cargo.toml
│   ├── tauri.conf.json
│   ├── capabilities/
│   ├── icons/
│   └── src/
│       ├── main.rs
│       ├── app_state.rs
│       ├── commands/
│       ├── server/
│       │   ├── mod.rs
│       │   ├── routes.rs
│       │   ├── range.rs
│       │   ├── auth.rs
│       │   ├── directory.rs
│       │   └── stream.rs
│       ├── shares/
│       ├── network/
│       ├── storage/
│       └── diagnostics/
├── tests/
└── docs/
    ├── protocol.md
    ├── security.md
    └── packaging.md
```

---

## 5. HTTP 与传输协议

### 5.1 路由设计

```text
GET  /                              -> 默认门户（仅展示显式公开的分享，未公开分享不出现在列表中）
GET  /:share_token                  -> 分享目录页（4 位字母数字短路径，单文件分享直达下载页）
GET  /:share_token/f/*path          -> 文件浏览/下载
GET  /:share_token/archive          -> 批量/文件夹流式 ZIP 打包下载（无 Content-Length / Range）
GET  /:share_token/api/list         -> JSON 列表
GET  /:share_token/api/stat         -> 分享状态
GET  /healthz                       -> 健康检查
```

桌面端控制接口通过 Tauri Commands 暴露，不通过局域网 HTTP 暴露管理能力。

### 5.2 文件下载

- 支持 `GET` 和 `HEAD`。
- 支持单段 `Range: bytes=start-end` 与 `If-Range` 一致性校验；遇到多段 `Range` 时默认回退 `200 OK` 全量传输（或按需扩展 `multipart/byteranges`）。
- 正确返回 `200`、`206`、`416`。
- 返回 `Accept-Ranges: bytes`、`Content-Length`、`Content-Range`、`ETag`、`Last-Modified`。
- 使用 `Tokio::fs::File` + `ReaderStream` 流式传输。
- 默认读缓冲 `512 KB – 2 MB`（可配置），兼顾吞吐与高并发下的内存占用上限，避免 32 并发时缓冲乘数超标。
- 客户端断开时立即取消流并释放文件句柄。
- 对空文件、超长路径、中文路径、特殊字符路径做测试。
- 路径必须经过规范化和根目录边界校验，禁止目录穿越。
- 符号链接策略默认“不跟随”，避免分享根目录被逃逸。

### 5.3 高吞吐策略

局域网下载的瓶颈通常是磁盘、网卡或客户端，而不是 HTTP 协议本身。第一阶段优化重点：

1. 流式传输，避免内存复制和全量缓冲。
2. 提高读取缓冲区，减少 syscall 次数。
3. 开启 TCP `TCP_NODELAY` 和 keep-alive。
4. 合理设置连接超时、请求超时和空闲超时。
5. 复用连接，避免频繁握手。
6. 支持 Range，允许浏览器/下载器断点续传和并行分片。
7. 默认不限速；启用限额时使用异步令牌桶，不阻塞 Tokio 工作线程。
8. 桌面端仅做轻量状态聚合，传输事件按 250–500 ms 合并推送，避免 IPC 风暴。

后续第二阶段再评估：

- Windows `TransmitFile`/平台零拷贝路径。
- Unix `sendfile`。
- 多 Range 分段并行下载协议。
- 接收端 Web Worker 分片下载与流式合并。
- 自适应并发数，根据 RTT、丢包和吞吐动态调整。

### 5.4 网络与地址选择

启动服务时枚举所有非回环 IPv4/IPv6 地址：

- 标记网卡类型：以太网、Wi-Fi、VPN、虚拟网卡。
- 默认选择“有默认路由且非虚拟”的地址生成二维码。
- 允许用户手动切换地址。
- 端口冲突时自动递增，范围建议 `41000–41999`；也允许固定端口。
- 防火墙与网络隔离提示：首次监听时展示平台相关帮助，重点识别 Windows “公用网络”入站拦截及路由器 AP 隔离（客户端隔离）场景，而不是静默失败。
- IPv4 为默认兼容路径；IPv6 作为可选显示，二维码仍优先 IPv4。

---

## 6. 安全设计

局域网不等于可信网络。默认安全策略：

- 每次分享生成高熵随机 token，不暴露真实磁盘路径。
- 默认只读，不允许上传、删除、重命名、移动。
- 可选 4–8 位 PIN；PIN 只用于临时分享，不替代 token，并对 PIN 校验接口按 IP + Share 维度做速率限制与失败冷却（防局域网暴力枚举）。
- token 可撤销、可过期、可限制最大访问次数。
- `.html` / `.htm` / `.svg` / `.xml` 等可执行类型强制 `Content-Disposition: attachment` 下载，并附带 `X-Content-Type-Options: nosniff` 与 `Content-Security-Policy: sandbox`，防止同源 XSS 窃取 PIN Cookie。
- 管理接口只允许 Tauri 前端调用，不绑定到局域网 HTTP。
- 严格 CSP，Tauri WebView 不允许加载任意外部脚本。
- Tauri capabilities 最小化：只开放文件选择、打开目录、剪贴板等必要权限。
- 目录根边界校验；拒绝 `..`、编码绕过、Windows UNC/ADS 路径和符号链接逃逸。
- 限制请求头大小、并发连接数和单连接空闲时间，降低 DoS 风险。
- 日志不记录完整 token、文件内容或敏感路径；默认脱敏。
- 不自动开启公网监听。即使绑定 `0.0.0.0`，也只在用户明确创建分享后开放。
- 默认禁止跨域管理请求；接收端只读页面按需返回最小 CORS 头。

后续可选：

- 临时自签 TLS。
- IP/网段白名单。
- 分享访问审计。
- 一次性下载链接。
- 上传目录隔离与病毒扫描钩子。

---

## 7. 数据结构草案

```rust
struct Share {
    id: String,
    token_hash: String,
    display_name: String,
    roots: Vec<ShareRoot>,
    permission: SharePermission,
    created_at: i64,
    expires_at: Option<i64>,
    max_downloads: Option<u64>,
    downloaded_bytes: u64,
    status: ShareStatus,
}

struct ShareRoot {
    source_path: PathBuf,
    virtual_name: String,
}

struct TransferSession {
    id: String,
    share_id: String,
    remote_addr: String,
    file_name: String,
    bytes_total: u64,
    bytes_sent: u64,
    started_at: i64,
    status: TransferStatus,
}
```

SQLite 只保存分享元数据、设置、统计和必要的审计信息，不复制用户文件。服务端校验使用 `token_hash`；若需要支持应用重启后继续恢复同一分享链接与二维码展示，需在本地存储可展示的 `token`（或由用户配置重启后自动失效），且日志始终对完整 token 脱敏。

多根聚合（`roots: Vec<ShareRoot>`）遇到同名文件或目录时，`virtual_name` 自动追加序号后缀去重，确保浏览器端路径唯一。

---

## 8. 前端设计系统

### 8.1 布局

- 左侧窄导航：主页、分享、传输、设置。
- 主内容区：可滚动卡片和实时状态。
- 窗口最小尺寸建议 `900 × 620`；支持最大化、全屏和窄窗口折叠导航。
- 接收端页面独立设计，不复用桌面端重型组件。

### 8.2 设计令牌

- 字体：系统中文字体优先，英文使用 Inter/system-ui。
- 圆角：12/16/24 px 三级。
- 阴影：低对比、多层柔和阴影。
- 色彩：中性底色 + 单一品牌强调色 + 状态色。
- 动效：150–220 ms，支持 `prefers-reduced-motion`。
- 图标：统一线性图标集，打包本地资源，不依赖 CDN。

### 8.3 可访问性

- 键盘可达。
- 清晰的 focus ring。
- 对比度满足 WCAG AA。
- 所有状态不只靠颜色表达。
- 拖拽之外必须提供文件选择按钮。

---

## 9. 性能目标

以下为验收目标，而非营销承诺：

| 指标 | 目标 |
|---|---|
| 冷启动到可操作 | 常见设备 < 1 s |
| 空闲内存 | 目标 < 120 MB |
| 安装包 | Windows x64 < 15 MB（不含 WebView2 运行时） |
| 1GbE 局域网吞吐 | ≥ 110 MB/s |
| 2.5GbE 局域网吞吐 | ≥ 280 MB/s（磁盘允许时） |
| 大文件内存占用 | 与文件大小基本无关，稳定在配置缓冲范围内 |
| UI 卡顿 | 传输过程中主界面仍保持 60 FPS |
| 断点续传 | 浏览器/下载器发起的 Range 请求可正确恢复 |
| 路径/文件名兼容 | 中文、空格、emoji、长路径、特殊符号通过测试 |

优化措施：

- Rust release 配置开启 LTO、strip、`codegen-units = 1`。
- 前端按路由拆包，首屏不加载图表等非必要模块。
- 传输统计在 Rust 侧聚合，前端低频订阅。
- 不使用轮询刷新传输状态。
- 图标与字体本地化，禁止运行时 CDN。
- WebView 中避免大型动画和持续重绘。

---

## 10. 跨平台兼容策略

### 10.1 Windows

- 目标 Windows 10 19041+ / Windows 11。
- 依赖 WebView2；安装器优先使用 Evergreen Bootstrapper，并提供离线 Fixed Runtime 包选项。
- 处理 Windows 长路径、UNC 路径、保留文件名、ADS 路径。
- 防火墙规则需明确提示，避免默认弹窗被忽略。
- 打包 NSIS 为主，MSI 作为企业分发补充。

### 10.2 macOS

- 目标 macOS 12+，优先支持 Apple Silicon 和 Intel 通用包。
- DMG 分发采用 Developer ID 签名 + Hardened Runtime + 公证（不强制开启 Mac App Sandbox），避免应用重启后持久化路径失效与 Security-Scoped Bookmarks 权限复杂度。
- 不依赖 Homebrew、Node、Python。
- DMG 分发；后续加入自动更新签名校验。

### 10.3 Linux

- 首期支持 Ubuntu 22.04+/Fedora 等主流桌面发行版。
- 依赖系统 WebKitGTK，需在安装文档中说明。
- 优先 AppImage，补充 deb/rpm。
- 对 Wayland/X11 的文件夹选择和打开目录行为进行回归测试；文档说明部分 Nvidia/Wayland 环境下 `WEBKIT_DISABLE_DMABUF_RENDERER=1` 兼容选项。

### 10.4 接收端浏览器

- 基线：Chrome/Edge 100+、Safari 15.4+、Firefox 100+。
- 目录页可降级到无 JS 的普通链接。
- 下载使用标准 HTTP，不依赖 File System Access API。
- 视频/PDF 预览失败时仍可回退为直接下载。

---

## 11. 测试策略

### 11.1 Rust 单元测试

- Range 解析：正常范围、开放范围、后缀范围、非法范围、空文件。
- 路径安全：`..`、编码穿越、反斜杠、UNC、符号链接、大小写差异。
- token 生成、哈希、过期、撤销。
- 并发下载计数、流量统计、限额。
- MIME 类型与 Content-Disposition 中文文件名。

### 11.2 集成测试

- 启动服务 -> 创建分享 -> 浏览器请求 -> 停止分享。
- 1 MB、100 MB、4 GB+ 文件下载。
- 并发 1/8/32 个连接。
- 下载中断后 Range 续传。
- 端口占用、无局域网地址、网卡切换。
- 服务异常退出后的资源回收。

### 11.3 UI/E2E

- 拖拽文件和文件夹。
- 创建分享、复制链接、二维码展示。
- 传输速率与完成状态更新。
- 窗口缩放、深浅色、键盘操作。
- 移动端尺寸的接收页截图回归。

### 11.4 压测与验收

- 使用 `iperf3` 先测网络基线。
- 使用 `curl`、浏览器、aria2 分别测试下载。
- 对比不同缓冲区和并发数下的吞吐与 CPU。
- 记录 1GbE/2.5GbE/10GbE 和 NVMe/机械盘场景。
- 如果服务端吞吐低于网络基线 80%，必须定位瓶颈后再发布。

---

## 12. 打包与发布

### Windows

- NSIS 安装包 + 可选 portable ZIP。
- WebView2 Bootstrapper / Fixed Runtime 两种分发策略。
- 可执行文件签名，发布 SHA256。
- 安装/卸载不删除用户分享记录，除非用户确认。

### macOS

- Universal DMG。
- Developer ID 签名 + notarization。
- 提供最低系统版本说明。
- 后续接入 Sparkle 或 Tauri updater，并强制验证签名。

### Linux

- AppImage 主分发，deb/rpm 补充。
- 提供 WebKitGTK 依赖说明。
- 发布校验和与版本变更记录。

---

## 13. 实施阶段

### Phase 0：项目骨架与协议定稿

- 初始化 Tauri 2 + React + TypeScript + Vite。
- 建立 Rust 模块、错误类型、日志和配置。
- 完成 `protocol.md`、`security.md`、`packaging.md`。
- 输出可运行的空壳窗口。

### Phase 1：核心可用版

- 目录/文件分享。
- 随机端口与局域网地址展示。
- 浏览器目录页。
- 流式下载、HEAD、Range、ETag、断点续传。
- token 访问和路径安全。
- 桌面端基础控制台与实时速度。
- Windows/macOS 本地构建验证。

### Phase 2：体验与安全增强

- 多分享管理、有效期、PIN、下载限额。
- 二维码、复制链接、网络诊断。
- SQLite 历史记录与设置持久化。
- 托盘、通知、深色/浅色主题。
- 三平台安装包和签名流程。

### Phase 3：性能与兼容优化

- 缓冲区/并发参数基准测试。
- 多网卡选择与地址优先级。
- 大文件、超长路径、中文/emoji 文件名专项测试。
- 优化 Windows/macOS/Linux 文件系统差异。
- 按需评估零拷贝与多连接分片下载。

### Phase 4：高级能力

- mDNS/UDP 自动发现。
- 手机上传到桌面。
- HTTPS/自签证书。
- 自动更新、崩溃上报、遥测开关。
- 插件化传输扩展，但不破坏核心只读安全模型。

---

## 14. 首版验收标准

满足以下条件才视为第一版完成：

- 用户选择文件夹后 3 步内完成分享。
- 手机扫码即可打开目录页并下载。
- 1 GB 文件在 1GbE 局域网可稳定达到接近线速。
- 下载中断后浏览器可续传。
- 中文、空格、emoji、超长文件名不出现 404 或乱码。
- 分享停止后旧链接立即失效。
- 无法通过路径穿越读取分享目录之外的文件。
- 传输大文件时内存不随文件大小增长。
- Windows、macOS、至少一种 Linux 发行版可完成打包和基本下载验证。
- 断网、端口占用、无可用网卡等异常有可理解的提示。

---

## 15. 关键决策摘要

1. **采用 Tauri 2 + Rust HTTP 服务，不使用内置 Node 进程。**
2. **先做局域网 HTTP 高速文件分发，不把 P2P 放进首版。**
3. **桌面端追求精致控制台体验，接收端追求最大浏览器兼容性。**
4. **Range 续传、流式读取、keep-alive、合理缓冲是首版性能核心。**
5. **只读和安全默认优先，分享令牌与路径边界必须从第一版就存在。**
6. **以真实局域网基准测试验收，不靠主观“感觉快”。**
