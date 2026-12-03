use serde::{Deserialize, Serialize};
use std::net::IpAddr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterfaceKind {
    Ethernet,
    Wifi,
    Vpn,
    Virtual,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkAddressInfo {
    pub name: String,
    pub ip: String,
    pub is_ipv4: bool,
    pub kind: InterfaceKind,
    pub is_recommended: bool,
}

fn classify_interface(name: &str) -> InterfaceKind {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("utun")
        || lower.starts_with("tun")
        || lower.starts_with("tap")
        || lower.starts_with("wg")
        || lower.contains("vpn")
        || lower.contains("tailscale")
        || lower.contains("zerotier")
        || lower.contains("clash")
        || lower.contains("mihomo")
    {
        InterfaceKind::Vpn
    } else if lower.starts_with("veth")
        || lower.starts_with("docker")
        || lower.starts_with("br-")
        || lower.starts_with("vmnet")
        || lower.starts_with("vbox")
        || lower.contains("hyper-v")
        || lower.contains("virtual")
        || lower.starts_with("awdl")
        || lower.starts_with("llw")
        || lower.starts_with("bridge")
    {
        InterfaceKind::Virtual
    } else if lower.starts_with("wl")
        || lower.contains("wi-fi")
        || lower.contains("wifi")
        || lower.contains("wlan")
        || lower == "en0"
    {
        InterfaceKind::Wifi
    } else if lower.starts_with("en")
        || lower.starts_with("eth")
        || lower.contains("ethernet")
    {
        InterfaceKind::Ethernet
    } else {
        InterfaceKind::Other
    }
}

fn is_usable_lan_ip(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            !v4.is_loopback() && !v4.is_link_local() && !v4.is_unspecified() && !v4.is_multicast()
        }
        IpAddr::V6(v6) => {
            !v6.is_loopback()
                && !v6.is_unspecified()
                && !v6.is_multicast()
                && (v6.segments()[0] & 0xffc0) != 0xfe80 // skip link-local fe80::/10
        }
    }
}

/// Enumerate non-loopback LAN addresses and mark the best candidate for QR code generation.
pub fn list_lan_addresses() -> Vec<NetworkAddressInfo> {
    let Ok(ifaces) = if_addrs::get_if_addrs() else {
        return Vec::new();
    };

    let mut result: Vec<NetworkAddressInfo> = ifaces
        .into_iter()
        .filter(|iface| !iface.is_loopback() && is_usable_lan_ip(&iface.ip()))
        .map(|iface| {
            let ip = iface.ip();
            let kind = classify_interface(&iface.name);
            NetworkAddressInfo {
                name: iface.name,
                ip: ip.to_string(),
                is_ipv4: ip.is_ipv4(),
                kind,
                is_recommended: false,
            }
        })
        .collect();

    // Sort priority: IPv4 > IPv6, Ethernet/Wifi > Other > Vpn > Virtual
    result.sort_by_key(|item| {
        let ip_score = if item.is_ipv4 { 0 } else { 1 };
        let kind_score = match item.kind {
            InterfaceKind::Ethernet => 0,
            InterfaceKind::Wifi => 1,
            InterfaceKind::Other => 2,
            InterfaceKind::Vpn => 3,
            InterfaceKind::Virtual => 4,
        };
        (ip_score, kind_score, item.name.clone(), item.ip.clone())
    });

    let best_idx = result
        .iter()
        .position(|item| item.is_ipv4 && !matches!(item.kind, InterfaceKind::Virtual | InterfaceKind::Vpn))
        .or_else(|| result.iter().position(|item| item.is_ipv4));

    if let Some(idx) = best_idx {
        result[idx].is_recommended = true;
    }

    result
}
