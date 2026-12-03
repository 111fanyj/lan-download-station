use crate::network::inspector::list_lan_addresses;
use crate::server::ServerStatusDto;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticItem {
    pub id: String,
    pub title: String,
    pub status: String, // "ok" | "warn" | "error"
    pub detail: String,
}

pub fn run_network_diagnostics(server_status: &ServerStatusDto) -> Vec<DiagnosticItem> {
    let mut items = Vec::new();
    let addrs = list_lan_addresses();
    let has_ipv4 = addrs.iter().any(|a| a.is_ipv4);

    items.push(if has_ipv4 {
        let primary = addrs
            .iter()
            .find(|a| a.is_recommended)
            .or_else(|| addrs.iter().find(|a| a.is_ipv4))
            .map(|a| format!("{} ({})", a.ip, a.name))
            .unwrap_or_default();
        DiagnosticItem {
            id: "lan_ip".into(),
            title: "局域网 IPv4 地址".into(),
            status: "ok".into(),
            detail: format!("已检测到可用局域网地址：{primary}，共 {} 个非回环接口。", addrs.len()),
        }
    } else {
        DiagnosticItem {
            id: "lan_ip".into(),
            title: "局域网 IPv4 地址".into(),
            status: "error".into(),
            detail: "未检测到可用的局域网 IPv4 地址，请检查 Wi-Fi 或网线连接。".into(),
        }
    });

    items.push(if server_status.running {
        DiagnosticItem {
            id: "http_listener".into(),
            title: "HTTP 分发服务".into(),
            status: "ok".into(),
            detail: format!(
                "正在监听 0.0.0.0:{}，支持 Range 断点续传与流式 ZIP。",
                server_status.port.unwrap_or(0)
            ),
        }
    } else {
        DiagnosticItem {
            id: "http_listener".into(),
            title: "HTTP 分发服务".into(),
            status: "warn".into(),
            detail: "服务当前未启动，创建分享或点击“启动服务”后将自动监听局域网端口。".into(),
        }
    });

    items.push(DiagnosticItem {
        id: "firewall_ap".into(),
        title: "防火墙与路由器隔离提示".into(),
        status: "warn".into(),
        detail: "若手机扫码无法打开：1) Windows 请确认当前 Wi-Fi 不是“公用网络”拦截了入站端口；2) macOS 若开启系统防火墙请允许本应用接收传入连接；3) 确认路由器未开启 AP/客户端隔离。".into(),
    });

    items
}
