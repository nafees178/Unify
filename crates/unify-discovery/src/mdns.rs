use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::UdpSocket;
use tokio::sync::watch;

pub const MDNS_ADDR: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
pub const MDNS_PORT: u16 = 5353;
const SERVICE_PTR: &str = "_unify._tcp.local";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MdnsPeer {
    pub instance_name: String,
    pub display_name: String,
    pub device_type: String,
    pub platform: String,
    pub host: Ipv4Addr,
    pub port: u16,
}

/// Detect the primary non-loopback local IPv4 address used for LAN routing.
pub fn detect_local_ipv4() -> Option<Ipv4Addr> {
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    let _ = sock.connect("8.8.8.8:80");
    match sock.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => Some(ip),
        _ => None,
    }
}

fn push_dns_name(buf: &mut Vec<u8>, name: &str) {
    for label in name.trim_end_matches('.').split('.') {
        if label.is_empty() || label.len() > 63 {
            continue;
        }
        buf.push(label.len() as u8);
        buf.extend_from_slice(label.as_bytes());
    }
    buf.push(0);
}

fn read_dns_name(pkt: &[u8], mut offset: usize) -> Option<(String, usize)> {
    let mut labels = Vec::new();
    let mut end_offset = None;
    let mut jumps = 0;

    loop {
        if offset >= pkt.len() || jumps > 16 {
            return None;
        }
        let len = pkt[offset];
        if len == 0 {
            if end_offset.is_none() {
                end_offset = Some(offset + 1);
            }
            break;
        }
        if (len & 0xC0) == 0xC0 {
            if offset + 1 >= pkt.len() {
                return None;
            }
            let ptr = (((len & 0x3F) as usize) << 8) | (pkt[offset + 1] as usize);
            if end_offset.is_none() {
                end_offset = Some(offset + 2);
            }
            offset = ptr;
            jumps += 1;
            continue;
        }
        let next = offset + 1 + len as usize;
        if next > pkt.len() {
            return None;
        }
        labels.push(String::from_utf8_lossy(&pkt[offset + 1..next]).into_owned());
        offset = next;
    }
    Some((labels.join("."), end_offset.unwrap_or(offset)))
}

fn push_rr_header(buf: &mut Vec<u8>, name: &str, rtype: u16, rclass: u16, ttl: u32) {
    push_dns_name(buf, name);
    buf.extend_from_slice(&rtype.to_be_bytes());
    buf.extend_from_slice(&rclass.to_be_bytes());
    buf.extend_from_slice(&ttl.to_be_bytes());
}

/// Build an RFC 6762 mDNS PTR query for `_unify._tcp.local.`.
pub fn build_query_packet() -> Vec<u8> {
    let mut buf = Vec::with_capacity(64);
    buf.extend_from_slice(&0u16.to_be_bytes()); // ID
    buf.extend_from_slice(&0u16.to_be_bytes()); // Flags (standard query)
    buf.extend_from_slice(&1u16.to_be_bytes()); // QDCOUNT
    buf.extend_from_slice(&0u16.to_be_bytes()); // ANCOUNT
    buf.extend_from_slice(&0u16.to_be_bytes()); // NSCOUNT
    buf.extend_from_slice(&0u16.to_be_bytes()); // ARCOUNT
    push_dns_name(&mut buf, SERVICE_PTR);
    buf.extend_from_slice(&12u16.to_be_bytes()); // QTYPE = PTR
    buf.extend_from_slice(&1u16.to_be_bytes());  // QCLASS = IN
    buf
}

/// Build an RFC 6762/6763 mDNS announcement packet (PTR + SRV + TXT + A).
/// Advertises ONLY non-sensitive metadata: no keys, credentials, or secrets.
pub fn build_announcement_packet(
    instance_label: &str,
    display_name: &str,
    device_type: &str,
    platform: &str,
    ip: Ipv4Addr,
    port: u16,
    ttl: u32,
) -> Vec<u8> {
    let safe_inst: String = instance_label
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .take(48)
        .collect();
    let full_instance = format!("{safe_inst}.{SERVICE_PTR}");
    let host_fqdn = format!("{safe_inst}.local");

    let mut buf = Vec::with_capacity(256);
    buf.extend_from_slice(&0u16.to_be_bytes());      // ID
    buf.extend_from_slice(&0x8400u16.to_be_bytes()); // Response + Authoritative
    buf.extend_from_slice(&0u16.to_be_bytes());      // QDCOUNT
    buf.extend_from_slice(&4u16.to_be_bytes());      // ANCOUNT (PTR, SRV, TXT, A)
    buf.extend_from_slice(&0u16.to_be_bytes());      // NSCOUNT
    buf.extend_from_slice(&0u16.to_be_bytes());      // ARCOUNT

    // 1. PTR: _unify._tcp.local -> <instance>._unify._tcp.local
    push_rr_header(&mut buf, SERVICE_PTR, 12, 1, ttl);
    let mut rdata = Vec::new();
    push_dns_name(&mut rdata, &full_instance);
    buf.extend_from_slice(&(rdata.len() as u16).to_be_bytes());
    buf.extend_from_slice(&rdata);

    // 2. SRV: <instance>._unify._tcp.local -> host:port
    push_rr_header(&mut buf, &full_instance, 33, 0x8001, ttl);
    rdata.clear();
    rdata.extend_from_slice(&0u16.to_be_bytes()); // priority
    rdata.extend_from_slice(&0u16.to_be_bytes()); // weight
    rdata.extend_from_slice(&port.to_be_bytes());
    push_dns_name(&mut rdata, &host_fqdn);
    buf.extend_from_slice(&(rdata.len() as u16).to_be_bytes());
    buf.extend_from_slice(&rdata);

    // 3. TXT: non-sensitive metadata
    push_rr_header(&mut buf, &full_instance, 16, 0x8001, ttl);
    rdata.clear();
    let attrs = [
        format!("name={}", display_name.chars().take(40).collect::<String>()),
        format!("device_type={device_type}"),
        format!("platform={platform}"),
        "proto=1".to_string(),
    ];
    for kv in attrs {
        let bytes = kv.as_bytes();
        if bytes.len() <= 255 {
            rdata.push(bytes.len() as u8);
            rdata.extend_from_slice(bytes);
        }
    }
    buf.extend_from_slice(&(rdata.len() as u16).to_be_bytes());
    buf.extend_from_slice(&rdata);

    // 4. A: <host>.local -> IPv4
    push_rr_header(&mut buf, &host_fqdn, 1, 0x8001, ttl);
    buf.extend_from_slice(&4u16.to_be_bytes());
    buf.extend_from_slice(&ip.octets());

    buf
}

/// Parse an incoming mDNS packet and extract any `_unify._tcp.local` peer announcement.
pub fn parse_announcement_packet(pkt: &[u8]) -> Option<MdnsPeer> {
    if pkt.len() < 12 {
        return None;
    }
    let flags = u16::from_be_bytes([pkt[2], pkt[3]]);
    if (flags & 0x8000) == 0 {
        return None; // Not a response
    }
    let qdcount = u16::from_be_bytes([pkt[4], pkt[5]]) as usize;
    let ancount = u16::from_be_bytes([pkt[6], pkt[7]]) as usize;
    let nscount = u16::from_be_bytes([pkt[8], pkt[9]]) as usize;
    let arcount = u16::from_be_bytes([pkt[10], pkt[11]]) as usize;

    let mut off = 12;
    for _ in 0..qdcount {
        let (_, next) = read_dns_name(pkt, off)?;
        off = next + 4;
        if off > pkt.len() {
            return None;
        }
    }

    let mut instance_name: Option<String> = None;
    let mut srv_host: Option<String> = None;
    let mut port: Option<u16> = None;
    let mut txt_map: HashMap<String, String> = HashMap::new();
    let mut a_records: HashMap<String, Ipv4Addr> = HashMap::new();

    for _ in 0..(ancount + nscount + arcount) {
        let (name, next) = read_dns_name(pkt, off)?;
        if next + 10 > pkt.len() {
            break;
        }
        let rtype = u16::from_be_bytes([pkt[next], pkt[next + 1]]);
        let rdlen = u16::from_be_bytes([pkt[next + 8], pkt[next + 9]]) as usize;
        let rdata_start = next + 10;
        let rdata_end = rdata_start + rdlen;
        if rdata_end > pkt.len() {
            break;
        }
        let name_lower = name.to_ascii_lowercase();
        match rtype {
            12 if name_lower == SERVICE_PTR => {
                if let Some((ptr, _)) = read_dns_name(pkt, rdata_start) {
                    instance_name = Some(ptr);
                }
            }
            33 if name_lower.ends_with(SERVICE_PTR) && rdlen > 6 => {
                if instance_name.is_none() {
                    instance_name = Some(name.clone());
                }
                port = Some(u16::from_be_bytes([pkt[rdata_start + 4], pkt[rdata_start + 5]]));
                if let Some((target, _)) = read_dns_name(pkt, rdata_start + 6) {
                    srv_host = Some(target.to_ascii_lowercase());
                }
            }
            16 if name_lower.ends_with(SERVICE_PTR) => {
                let mut i = rdata_start;
                while i < rdata_end {
                    let l = pkt[i] as usize;
                    i += 1;
                    if i + l > rdata_end {
                        break;
                    }
                    let s = String::from_utf8_lossy(&pkt[i..i + l]);
                    if let Some((k, v)) = s.split_once('=') {
                        txt_map.insert(k.to_ascii_lowercase(), v.to_string());
                    }
                    i += l;
                }
            }
            1 if rdlen == 4 => {
                let ip = Ipv4Addr::new(
                    pkt[rdata_start],
                    pkt[rdata_start + 1],
                    pkt[rdata_start + 2],
                    pkt[rdata_start + 3],
                );
                a_records.insert(name_lower, ip);
            }
            _ => {}
        }
        off = rdata_end;
    }

    let inst = instance_name?;
    let peer_port = port?;
    let host_ip = srv_host
        .as_ref()
        .and_then(|h| a_records.get(h).copied())
        .or_else(|| a_records.values().next().copied())?;
    if host_ip.is_unspecified() || host_ip.is_loopback() || peer_port == 0 {
        return None;
    }
    Some(MdnsPeer {
        display_name: txt_map.get("name").cloned().unwrap_or_else(|| inst.clone()),
        device_type: txt_map.get("device_type").cloned().unwrap_or_else(|| "unknown".into()),
        platform: txt_map.get("platform").cloned().unwrap_or_else(|| "unknown".into()),
        instance_name: inst,
        host: host_ip,
        port: peer_port,
    })
}

/// Start a pure-Rust background mDNS advertiser + browser for `_unify._tcp.local.`.
/// Calls `on_peer` whenever a remote Unify peer is discovered on the LAN.
pub fn spawn_mdns_loop(
    instance_label: String,
    display_name: String,
    device_type: String,
    platform: String,
    port: u16,
    on_peer: Arc<dyn Fn(MdnsPeer) + Send + Sync>,
    mut shutdown: watch::Receiver<bool>,
) {
    tokio::spawn(async move {
        let local_ip = match detect_local_ipv4() {
            Some(ip) => ip,
            None => return,
        };
        let sock = match UdpSocket::bind(SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, MDNS_PORT))).await {
            Ok(s) => s,
            // Fallback ephemeral port if 5353 is already exclusively bound on the OS
            Err(_) => match UdpSocket::bind("0.0.0.0:0").await {
                Ok(s) => s,
                Err(_) => return,
            },
        };
        let _ = sock.join_multicast_v4(MDNS_ADDR, Ipv4Addr::UNSPECIFIED);
        let target = SocketAddr::V4(SocketAddrV4::new(MDNS_ADDR, MDNS_PORT));
        let self_instance_prefix = format!(
            "{}.",
            instance_label
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
                .take(48)
                .collect::<String>()
                .to_ascii_lowercase()
        );
        let seen = Arc::new(Mutex::new(HashMap::<String, u64>::new()));
        let mut buf = vec![0u8; 2048];
        let mut interval = tokio::time::interval(Duration::from_secs(6));
        let query_pkt = build_query_packet();
        let announce_pkt = build_announcement_packet(
            &instance_label,
            &display_name,
            &device_type,
            &platform,
            local_ip,
            port,
            120,
        );

        loop {
            tokio::select! {
                _ = shutdown.changed() => {
                    if *shutdown.borrow() {
                        let goodbye = build_announcement_packet(
                            &instance_label, &display_name, &device_type, &platform, local_ip, port, 0
                        );
                        let _ = sock.send_to(&goodbye, target).await;
                        break;
                    }
                }
                _ = interval.tick() => {
                    let _ = sock.send_to(&announce_pkt, target).await;
                    let _ = sock.send_to(&query_pkt, target).await;
                }
                res = sock.recv_from(&mut buf) => {
                    if let Ok((n, _src)) = res {
                        if let Some(peer) = parse_announcement_packet(&buf[..n]) {
                            let inst_lower = peer.instance_name.to_ascii_lowercase();
                            if inst_lower.starts_with(&self_instance_prefix) && peer.host == local_ip {
                                continue;
                            }
                            if let Ok(mut map) = seen.lock() {
                                map.insert(inst_lower, peer.port as u64);
                            }
                            on_peer(peer);
                        }
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mdns_announcement_roundtrip_and_filters_loopback() {
        let pkt = build_announcement_packet(
            "Unify-TestPC",
            "My Windows PC",
            "desktop",
            "windows",
            Ipv4Addr::new(192, 168, 1, 42),
            42420,
            120,
        );
        let parsed = parse_announcement_packet(&pkt).expect("should parse valid announcement");
        assert_eq!(parsed.display_name, "My Windows PC");
        assert_eq!(parsed.device_type, "desktop");
        assert_eq!(parsed.platform, "windows");
        assert_eq!(parsed.host, Ipv4Addr::new(192, 168, 1, 42));
        assert_eq!(parsed.port, 42420);

        let loopback = build_announcement_packet(
            "Bad",
            "Bad",
            "phone",
            "android",
            Ipv4Addr::new(127, 0, 0, 1),
            42420,
            120,
        );
        assert!(parse_announcement_packet(&loopback).is_none());

        let q = build_query_packet();
        assert!(parse_announcement_packet(&q).is_none());
    }
}
