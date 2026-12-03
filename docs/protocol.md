# HTTP 与传输协议规范

## 1. 路由设计

所有局域网 HTTP 路由仅提供只读分享能力，不暴露任何管理控制接口。

| 方法 | 路径 | 说明 |
|---|---|---|
| `GET` | `/` | 默认门户，仅展示显式设为公开可见的分享列表 |
| `GET` | `/s/:share_token/` | 分享目录页（单文件分享直达下载卡片；若启用 PIN 且未认证则返回 PIN 验证页） |
| `POST` | `/s/:share_token/auth` | 提交 PIN 码验证，成功后签发 `HttpOnly; SameSite=Lax` Cookie |
| `GET` / `HEAD` | `/s/:share_token/f/{*path}` | 文件浏览或流式下载（支持 `Range`、`If-Range`、`?download=1`） |
| `GET` | `/s/:share_token/archive` | 批量/目录流式 ZIP 打包下载（Store 模式，无 `Content-Length` 与 `Range`） |
| `GET` | `/s/:share_token/api/list` | 目录 JSON 列表（支持 `?path=...`） |
| `GET` | `/s/:share_token/api/stat` | 分享元数据与当前状态 |
| `GET` | `/healthz` | 服务健康检查（返回 `200 OK`） |

## 2. Range 与断点续传

- 响应头固定包含 `Accept-Ranges: bytes`、`ETag`、`Last-Modified`。
- 支持单段 `Range`：
  - `bytes=start-end`
  - `bytes=start-`
  - `bytes=-suffix`
- 若请求携带 `If-Range` 且与当前 `ETag` 或 `Last-Modified` 不匹配，回退至 `200 OK` 返回完整文件，防止本地文件变更后客户端拼接损坏数据。
- 若请求多段 `Range`（含逗号分隔），默认回退 `200 OK` 全量传输。
- 非法或越界 `Range` 返回 `416 Range Not Satisfiable` 与 `Content-Range: bytes */<total>`。
- 空文件（0 字节）对 `Range` 请求返回 `416`（或对普通 `GET` 返回 `200 OK`、`Content-Length: 0`）。

## 3. 文件名编码与预览策略

- `Content-Disposition` 同时提供 ASCII 回退与 RFC 5987 UTF-8 编码：
  `attachment; filename="fallback"; filename*=UTF-8''<percent-encoded>`
- 携带 `?download=1` 时强制 `attachment`；未携带时对安全可预览类型（图片、音视频、PDF、纯文本）使用 `inline`。
- `.html`、`.htm`、`.svg`、`.xml` 等可执行脚本类型**始终强制 `attachment`**，并附带 `X-Content-Type-Options: nosniff` 与 `Content-Security-Policy: sandbox`。
