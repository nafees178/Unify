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

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LocalInterface {
    pub name: String,
    pub ip: String,
    pub kind: String,
    pub preferred: bool,
}

fn is_virtual_or_vpn_name(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    [
        "vgate",
        "vpn",
        "wireguard",
        "openvpn",
        "zerotier",
        "tailscale",
        "hamachi",
        "wsl",
        "hyper-v",
        "vethernet",
        "virtualbox",
        "vmware",
        "vbox",
        "bluetooth",
        "teredo",
        "isatap",
        "tap-",
        "tun",
        "nordlynx",
        "mullvad",
        "proton",
        "cloudflare",
        "warp",
        "loopback",
    ]
    .iter()
    .any(|kw| l.contains(kw))
}

fn is_usable_lan_ipv4(ip: Ipv4Addr) -> bool {
    !ip.is_loopback() && !ip.is_unspecified() && !ip.is_link_local() && !ip.is_multicast() && !ip.is_broadcast()
}

fn score_interface(name: &str, description: &str, if_type: u32, ip: Ipv4Addr, prefix_len: u8) -> Option<(i32, String)> {
    if !is_usable_lan_ipv4(ip) {
        return None;
    }
    // Reject point-to-point /32 VPN addresses and loopback/tunnel adapter types.
    if prefix_len >= 31 || if_type == 24 || if_type == 131 || if_type == 53 {
        return None;
    }
    let combined = format!("{name} {description}");
    if is_virtual_or_vpn_name(&combined) {
        return None;
    }
    let mut score = 0;
    let kind = if if_type == 71 {
        score += 50;
        "wifi"
    } else if if_type == 6 {
        score += 45;
        "ethernet"
    } else {
        score += 10;
        "lan"
    };
    let oct = ip.octets();
    if oct[0] == 192 && oct[1] == 168 {
        score += 40;
    } else if oct[0] == 10 {
        score += 30;
    } else if oct[0] == 172 && (16..=31).contains(&oct[1]) {
        score += 20;
    }
    Some((score, kind.to_string()))
}

/// Enumerate active real LAN IPv4 interfaces, ordered best-first (Wi-Fi/Ethernet RFC1918 before others).
/// Excludes loopback, link-local (169.254.x.x), /32 point-to-point VPNs, and virtual adapters (e.g. vgate0/WSL/Hyper-V).
pub fn list_local_ipv4_interfaces() -> Vec<LocalInterface> {
    #[cfg(target_os = "windows")]
    {
        let mut ranked = win_enum_interfaces();
        if !ranked.is_empty() {
            ranked.sort_by(|a, b| b.0.cmp(&a.0));
            return ranked
                .into_iter()
                .enumerate()
                .map(|(i, (_score, name, ip, kind))| LocalInterface {
                    name,
                    ip: ip.to_string(),
                    kind,
                    preferred: i == 0,
                })
                .collect();
        }
    }
    // Fallback for non-Windows or when adapter enumeration returns nothing
    if let Some(ip) = fallback_udp_ipv4() {
        return vec![LocalInterface {
            name: "Primary".into(),
            ip: ip.to_string(),
            kind: "lan".into(),
            preferred: true,
        }];
    }
    Vec::new()
}

fn fallback_udp_ipv4() -> Option<Ipv4Addr> {
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    let _ = sock.connect("8.8.8.8:80");
    match sock.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) if is_usable_lan_ipv4(ip) => Some(ip),
        _ => None,
    }
}

/// Detect the primary real LAN IPv4 address (prefers Wi-Fi / Ethernet RFC1918 over VPN/virtual adapters).
pub fn detect_local_ipv4() -> Option<Ipv4Addr> {
    list_local_ipv4_interfaces()
        .into_iter()
        .find_map(|iface| iface.ip.parse::<Ipv4Addr>().ok())
}

#[cfg(target_os = "windows")]
fn win_enum_interfaces() -> Vec<(i32, String, Ipv4Addr, String)> {
    use std::ffi::c_void;
    const AF_INET: u32 = 2;
    const GAA_FLAG_SKIP_ANYCAST: u32 = 0x0002;
    const GAA_FLAG_SKIP_MULTICAST: u32 = 0x0004;
    const GAA_FLAG_SKIP_DNS_SERVER: u32 = 0x0008;
    const IF_OPER_STATUS_UP: i32 = 1;
    const ERROR_BUFFER_OVERFLOW: u32 = 111;

    #[repr(C)]
    struct SocketAddress {
        lp_sockaddr: *const u8,
        i_sockaddr_length: i32,
    }
    #[repr(C)]
    struct IpAdapterUnicastAddressLh {
        length: u32,
        flags: u32,
        next: *const IpAdapterUnicastAddressLh,
        address: SocketAddress,
        prefix_origin: i32,
        suffix_origin: i32,
        dad_state: i32,
        valid_lifetime: u32,
        preferred_lifetime: u32,
        lease_lifetime: u32,
        on_link_prefix_length: u8,
    }
    #[repr(C)]
    struct IpAdapterAddressesLh {
        length: u32,
        if_index: u32,
        next: *const IpAdapterAddressesLh,
        adapter_name: *const u8,
        first_unicast_address: *const IpAdapterUnicastAddressLh,
        first_anycast_address: *const c_void,
        first_multicast_address: *const c_void,
        first_dns_server_address: *const c_void,
        dns_suffix: *const u16,
        description: *const u16,
        friendly_name: *const u16,
        physical_address: [u8; 8],
        physical_address_length: u32,
        flags: u32,
        mtu: u32,
        if_type: u32,
        oper_status: i32,
    }

    #[link(name = "iphlpapi")]
    unsafe extern "system" {
        fn GetAdaptersAddresses(
            family: u32,
            flags: u32,
            reserved: *mut c_void,
            adapter_addresses: *mut u8,
            size_pointer: *mut u32,
        ) -> u32;
    }

    unsafe fn wide_to_string(ptr: *const u16) -> String {
        if ptr.is_null() {
            return String::new();
        }
        let mut len = 0usize;
        while len < 256 && unsafe { *ptr.add(len) } != 0 {
            len += 1;
        }
        String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(ptr, len) })
    }

    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut buf_len: u32 = 16384;
    let mut buf = vec![0u8; buf_len as usize];
    let mut rc = unsafe { GetAdaptersAddresses(AF_INET, flags, std::ptr::null_mut(), buf.as_mut_ptr(), &mut buf_len) };
    if rc == ERROR_BUFFER_OVERFLOW {
        buf.resize(buf_len as usize, 0);
        rc = unsafe { GetAdaptersAddresses(AF_INET, flags, std::ptr::null_mut(), buf.as_mut_ptr(), &mut buf_len) };
    }
    if rc != 0 {
        return Vec::new();
    }

    let mut results = Vec::new();
    let mut curr = buf.as_ptr() as *const IpAdapterAddressesLh;
    while !curr.is_null() {
        let adapter = unsafe { &*curr };
        if adapter.oper_status == IF_OPER_STATUS_UP {
            let friendly = unsafe { wide_to_string(adapter.friendly_name) };
            let desc = unsafe { wide_to_string(adapter.description) };
            let mut uni = adapter.first_unicast_address;
            while !uni.is_null() {
                let u = unsafe { &*uni };
                // DadState: 4 = IpDadStatePreferred (skip Tentative 1 / Deprecated 3)
                if u.dad_state == 4 && !u.address.lp_sockaddr.is_null() && u.address.i_sockaddr_length >= 8 {
                    let family = unsafe {
                        u16::from_ne_bytes([*u.address.lp_sockaddr, *u.address.lp_sockaddr.add(1)])
                    };
                    if family == 2 {
                        let ip = unsafe {
                            Ipv4Addr::new(
                                *u.address.lp_sockaddr.add(4),
                                *u.address.lp_sockaddr.add(5),
                                *u.address.lp_sockaddr.add(6),
                                *u.address.lp_sockaddr.add(7),
                            )
                        };
                        if let Some((score, kind)) =
                            score_interface(&friendly, &desc, adapter.if_type, ip, u.on_link_prefix_length)
                        {
                            results.push((score, friendly.clone(), ip, kind));
                        }
                    }
                }
                uni = u.next;
            }
        }
        curr = adapter.next;
    }
    results
}

#[cfg(target_os = "windows")]
fn bind_mdns_socket(local_ip: Ipv4Addr) -> Option<UdpSocket> {
    use std::os::windows::io::FromRawSocket;
    const AF_INET: i32 = 2;
    const SOCK_DGRAM: i32 = 2;
    const IPPROTO_UDP: i32 = 17;
    const IPPROTO_IP: i32 = 0;
    const SOL_SOCKET: i32 = 0xFFFF;
    const SO_REUSEADDR: i32 = 0x0004;
    const IP_MULTICAST_IF: i32 = 9;
    const FIONBIO: i32 = -2147195266i32; // 0x8004667E
    const INVALID_SOCKET: usize = !0usize;

    #[repr(C)]
    struct SockAddrIn {
        sin_family: u16,
        sin_port: u16,
        sin_addr: [u8; 4],
        sin_zero: [u8; 8],
    }

    #[link(name = "ws2_32")]
    unsafe extern "system" {
        fn socket(af: i32, kind: i32, proto: i32) -> usize;
        fn setsockopt(s: usize, level: i32, optname: i32, optval: *const u8, optlen: i32) -> i32;
        fn bind(s: usize, name: *const SockAddrIn, namelen: i32) -> i32;
        fn ioctlsocket(s: usize, cmd: i32, argp: *mut u32) -> i32;
        fn closesocket(s: usize) -> i32;
    }

    // Ensure Winsock is initialized via a temporary std socket.
    let _init = std::net::UdpSocket::bind("127.0.0.1:0").ok()?;
    drop(_init);

    let raw = unsafe { socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP) };
    if raw == INVALID_SOCKET {
        return None;
    }
    let reuse: i32 = 1;
    unsafe {
        setsockopt(raw, SOL_SOCKET, SO_REUSEADDR, &reuse as *const i32 as *const u8, 4);
    }
    let addr = SockAddrIn {
        sin_family: AF_INET as u16,
        sin_port: MDNS_PORT.to_be(),
        sin_addr: [0, 0, 0, 0],
        sin_zero: [0; 8],
    };
    let bound = unsafe { bind(raw, &addr, std::mem::size_of::<SockAddrIn>() as i32) };
    if bound != 0 {
        // Fallback to ephemeral port if policy blocks shared 5353 bind
        let eph = SockAddrIn { sin_port: 0, ..addr };
        if unsafe { bind(raw, &eph, std::mem::size_of::<SockAddrIn>() as i32) } != 0 {
            unsafe { closesocket(raw) };
            return None;
        }
    }
    let if_octets = local_ip.octets();
    unsafe {
        setsockopt(raw, IPPROTO_IP, IP_MULTICAST_IF, if_octets.as_ptr(), 4);
        let mut nonblocking: u32 = 1;
        ioctlsocket(raw, FIONBIO, &mut nonblocking);
    }
    let std_sock = unsafe { std::net::UdpSocket::from_raw_socket(raw as u64) };
    let _ = std_sock.join_multicast_v4(&MDNS_ADDR, &local_ip);
    UdpSocket::from_std(std_sock).ok()
}

#[cfg(not(target_os = "windows"))]
async fn bind_mdns_socket_async(local_ip: Ipv4Addr) -> Option<UdpSocket> {
    let sock = match UdpSocket::bind(SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, MDNS_PORT))).await {
        Ok(s) => s,
        Err(_) => UdpSocket::bind("0.0.0.0:0").await.ok()?,
    };
    let _ = sock.join_multicast_v4(MDNS_ADDR, local_ip);
    Some(sock)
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

/// Return true if `pkt` is an mDNS query asking for `_unify._tcp.local.`.
pub fn is_unify_query_packet(pkt: &[u8]) -> bool {
    if pkt.len() < 12 {
        return false;
    }
    let flags = u16::from_be_bytes([pkt[2], pkt[3]]);
    if (flags & 0x8000) != 0 {
        return false; // response, not query
    }
    let qdcount = u16::from_be_bytes([pkt[4], pkt[5]]) as usize;
    let mut off = 12;
    for _ in 0..qdcount {
        let Some((name, next)) = read_dns_name(pkt, off) else {
            return false;
        };
        if next + 4 > pkt.len() {
            return false;
        }
        let qtype = u16::from_be_bytes([pkt[next], pkt[next + 1]]);
        if name.eq_ignore_ascii_case(SERVICE_PTR) && (qtype == 12 || qtype == 255) {
            return true;
        }
        off = next + 4;
    }
    false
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
    if !is_usable_lan_ipv4(host_ip) || peer_port == 0 {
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

/// Start a pure-Rust background mDNS advertiser + responder + browser for `_unify._tcp.local.`.
/// Binds UDP 5353 with `SO_REUSEADDR` and pins multicast to the highest-priority real LAN adapter.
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
        #[cfg(target_os = "windows")]
        let sock = match bind_mdns_socket(local_ip) {
            Some(s) => s,
            None => return,
        };
        #[cfg(not(target_os = "windows"))]
        let sock = match bind_mdns_socket_async(local_ip).await {
            Some(s) => s,
            None => return,
        };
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
        let mut interval = tokio::time::interval(Duration::from_secs(4));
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
                    if let Ok((n, src)) = res {
                        if is_unify_query_packet(&buf[..n]) {
                            // Respond promptly to both multicast and direct requester (helps Android NSD resolve fast).
                            let _ = sock.send_to(&announce_pkt, target).await;
                            if src.ip() != std::net::IpAddr::V4(local_ip) {
                                let _ = sock.send_to(&announce_pkt, src).await;
                            }
                            continue;
                        }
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
        assert!(is_unify_query_packet(&q));
        assert!(!is_unify_query_packet(&pkt));
    }

    #[test]
    fn filters_vpn_and_virtual_adapters_prefers_wifi_rfc1918() {
        assert!(score_interface("vgate0", "WireGuard Tunnel", 53, Ipv4Addr::new(172, 30, 254, 56), 32).is_none());
        assert!(score_interface("OpenVPN Connect", "TAP", 6, Ipv4Addr::new(10, 8, 0, 2), 24).is_none());
        assert!(score_interface("Ethernet", "Realtek", 6, Ipv4Addr::new(169, 254, 1, 2), 16).is_none());
        let (wifi_score, wifi_kind) =
            score_interface("Wi-Fi", "Intel Wi-Fi 6", 71, Ipv4Addr::new(192, 168, 0, 103), 24).unwrap();
        let (eth_score, _) =
            score_interface("Ethernet", "Realtek PCIe", 6, Ipv4Addr::new(192, 168, 1, 50), 24).unwrap();
        assert_eq!(wifi_kind, "wifi");
        assert!(wifi_score >= eth_score);
    }

    #[test]
    fn live_adapter_enum_and_mdns_bind_smoke() {
        let ifaces = list_local_ipv4_interfaces();
        eprintln!("Detected LAN interfaces: {ifaces:?}");
        for i in &ifaces {
            assert!(!i.name.to_ascii_lowercase().contains("vgate"), "VPN adapter leaked: {i:?}");
            assert!(!i.ip.starts_with("127."), "loopback leaked: {i:?}");
            assert!(!i.ip.starts_with("169.254."), "link-local leaked: {i:?}");
        }
        #[cfg(target_os = "windows")]
        if let Some(ip) = detect_local_ipv4() {
            let rt = tokio::runtime::Runtime::new().unwrap();
            rt.block_on(async move {
                let sock = bind_mdns_socket(ip).expect("SO_REUSEADDR mDNS socket should bind");
                eprintln!("mDNS socket bound on: {:?}", sock.local_addr());
            });
        }
    }
}
