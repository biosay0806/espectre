// 网络层：HTTP / 端口扫描 / WiFi 信息 / MAC 查询 / 极简 JSON 取值
// 全部用标准库 + 系统 API，不引入任何 crate
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::Duration;

pub const PORT: u16 = 62587;
pub const API: &str = "/espectre/v1";
pub const ORIGIN: &str = "https://espectre.dev";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[link(name = "iphlpapi")]
extern "system" {
    fn SendARP(dest: u32, src: u32, mac: *mut u8, len: *mut u32) -> u32;
}

// ---------- WlanAPI：读信道不依赖系统语言 ----------
// netsh 的字段名跟着系统语言变（简中「信道」、英文「Channel」等），
// 用中文关键字去匹配在非简体中文系统上会读不到，所以优先走这个 API。
#[repr(C)]
struct WlanInterfaceInfo {
    guid: [u8; 16],
    desc: [u16; 256],
    state: u32,
}

#[repr(C)]
struct WlanInterfaceInfoList {
    count: u32,
    index: u32,
    // 后面紧跟 count 个 WlanInterfaceInfo
}

#[link(name = "wlanapi")]
extern "system" {
    fn WlanOpenHandle(
        version: u32,
        reserved: *mut u8,
        negotiated: *mut u32,
        handle: *mut isize,
    ) -> u32;
    fn WlanCloseHandle(handle: isize, reserved: *mut u8) -> u32;
    fn WlanEnumInterfaces(handle: isize, reserved: *mut u8, list: *mut *mut u8) -> u32;
    fn WlanQueryInterface(
        handle: isize,
        guid: *const u8,
        opcode: u32,
        reserved: *mut u8,
        data_size: *mut u32,
        data: *mut *mut u8,
        value_type: *mut u32,
    ) -> u32;
    fn WlanFreeMemory(mem: *mut u8);
}

const WLAN_INTF_OPCODE_CURRENT_CONNECTION: u32 = 7;
const WLAN_INTF_OPCODE_CHANNEL_NUMBER: u32 = 8;
const WLAN_INTERFACE_STATE_CONNECTED: u32 = 1;

/// 用 WlanAPI 读当前连接的信道。读不到返回 0。
pub fn wifi_channel_api() -> i32 {
    unsafe {
        let mut handle: isize = 0;
        let mut negotiated: u32 = 0;
        if WlanOpenHandle(2, std::ptr::null_mut(), &mut negotiated, &mut handle) != 0 {
            return 0;
        }

        let mut result = 0i32;
        let mut list: *mut u8 = std::ptr::null_mut();
        if WlanEnumInterfaces(handle, std::ptr::null_mut(), &mut list) == 0 && !list.is_null() {
            let head = list as *const WlanInterfaceInfoList;
            let count = (*head).count as usize;
            let base = list.add(std::mem::size_of::<WlanInterfaceInfoList>())
                as *const WlanInterfaceInfo;

            for i in 0..count {
                let info = &*base.add(i);
                if info.state != WLAN_INTERFACE_STATE_CONNECTED {
                    continue;
                }
                let mut data_size: u32 = 0;
                let mut data: *mut u8 = std::ptr::null_mut();
                let mut value_type: u32 = 0;
                if WlanQueryInterface(
                    handle,
                    info.guid.as_ptr(),
                    WLAN_INTF_OPCODE_CHANNEL_NUMBER,
                    std::ptr::null_mut(),
                    &mut data_size,
                    &mut data,
                    &mut value_type,
                ) == 0
                    && !data.is_null()
                    && data_size >= 4
                {
                    result = *(data as *const u32) as i32;
                    WlanFreeMemory(data);
                    break;
                }
                if !data.is_null() {
                    WlanFreeMemory(data);
                }
            }
            WlanFreeMemory(list);
        }

        WlanCloseHandle(handle, std::ptr::null_mut());
        result
    }
}

/// 用 WlanAPI 读当前连接的 SSID（UTF-16）。读不到返回空串。
pub fn wifi_ssid_api() -> String {
    unsafe {
        let mut handle: isize = 0;
        let mut negotiated: u32 = 0;
        if WlanOpenHandle(2, std::ptr::null_mut(), &mut negotiated, &mut handle) != 0 {
            return String::new();
        }

        let mut result = String::new();
        let mut list: *mut u8 = std::ptr::null_mut();
        if WlanEnumInterfaces(handle, std::ptr::null_mut(), &mut list) == 0 && !list.is_null() {
            let head = list as *const WlanInterfaceInfoList;
            let count = (*head).count as usize;
            let base = list.add(std::mem::size_of::<WlanInterfaceInfoList>())
                as *const WlanInterfaceInfo;

            'outer: for i in 0..count {
                let info = &*base.add(i);
                if info.state != WLAN_INTERFACE_STATE_CONNECTED {
                    continue;
                }
                let mut data_size: u32 = 0;
                let mut data: *mut u8 = std::ptr::null_mut();
                let mut value_type: u32 = 0;
                if WlanQueryInterface(
                    handle,
                    info.guid.as_ptr(),
                    WLAN_INTF_OPCODE_CURRENT_CONNECTION,
                    std::ptr::null_mut(),
                    &mut data_size,
                    &mut data,
                    &mut value_type,
                ) == 0
                    && !data.is_null()
                {
                    // WLAN_CONNECTION_ATTRIBUTES:
                    //   isState: u32
                    //   wlanConnectionMode: u32
                    //   strProfileName: [u16; 256]
                    //   wlanAssociationAttributes:
                    //     dot11Ssid: { uSSIDLength: u32, ucSSID: [u8; 32] }
                    let ssid_len_off = 4 + 4 + 512;
                    if data_size as usize >= ssid_len_off + 4 + 32 {
                        let len_ptr = data.add(ssid_len_off) as *const u32;
                        let len = (*len_ptr as usize).min(32);
                        if len > 0 {
                            let ssid_bytes =
                                std::slice::from_raw_parts(data.add(ssid_len_off + 4), len);
                            result = String::from_utf8_lossy(ssid_bytes).to_string();
                        }
                    }
                    WlanFreeMemory(data);
                    if !result.is_empty() {
                        break 'outer;
                    }
                } else if !data.is_null() {
                    WlanFreeMemory(data);
                }
            }
            WlanFreeMemory(list);
        }

        WlanCloseHandle(handle, std::ptr::null_mut());
        result
    }
}

// ---------- 隐藏窗口执行外部命令 ----------
pub fn hidden(args: &[&str]) -> Vec<u8> {
    if args.is_empty() {
        return Vec::new();
    }
    let mut c = Command::new(args[0]);
    c.args(&args[1..]);
    c.creation_flags(CREATE_NO_WINDOW);
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    match c.output() {
        Ok(o) => o.stdout,
        Err(_) => Vec::new(),
    }
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || hay.len() < needle.len() {
        return false;
    }
    hay.windows(needle.len()).any(|w| w == needle)
}

// ---------- HTTP ----------
/// 返回 (状态码, body)。网络错误返回 Err。
pub fn http(ip: &str, path: &str, method: &str, body: Option<&str>, timeout_ms: u64) -> Result<(u16, String), String> {
    if ip.trim().is_empty() {
        return Err("IP 为空".into());
    }
    let addr: SocketAddr = format!("{}:{}", ip.trim(), PORT)
        .parse()
        .map_err(|_| format!("IP 格式不对: {}", ip))?;
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(timeout_ms))
        .map_err(|e| format!("连不上 {}: {}", ip, e))?;
    s.set_read_timeout(Some(Duration::from_millis(timeout_ms))).ok();
    s.set_write_timeout(Some(Duration::from_millis(timeout_ms))).ok();

    let mut req = format!(
        "{} {}{} HTTP/1.1\r\nHost: {}:{}\r\nOrigin: {}\r\nAccept: application/json\r\nUser-Agent: ESPectreConsole/1.0\r\nConnection: close\r\n",
        method, API, path, ip, PORT, ORIGIN
    );
    if let Some(b) = body {
        req.push_str(&format!("Content-Type: application/json\r\nContent-Length: {}\r\n\r\n", b.len()));
        req.push_str(b);
    } else {
        req.push_str("\r\n");
    }
    s.write_all(req.as_bytes()).map_err(|e| format!("发送失败: {}", e))?;

    let mut buf: Vec<u8> = Vec::new();
    let mut tmp = [0u8; 2048];
    loop {
        match s.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if buf.len() > 262_144 {
                    break;
                }
                // 已经收齐 headers + Content-Length 就提前结束，不依赖服务器关连接
                if let Some(hp) = find(&buf, b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&buf[..hp]).to_lowercase();
                    if let Some(p) = head.find("content-length:") {
                        let rest = &head[p + 15..];
                        let num: String = rest.trim_start().chars().take_while(|c| c.is_ascii_digit()).collect();
                        if let Ok(cl) = num.parse::<usize>() {
                            if buf.len() >= hp + 4 + cl {
                                break;
                            }
                        }
                    }
                }
            }
            Err(_) => break,
        }
    }
    if buf.is_empty() {
        return Err("设备无响应".into());
    }
    let hp = find(&buf, b"\r\n\r\n").ok_or_else(|| "响应不完整".to_string())?;
    let head = String::from_utf8_lossy(&buf[..hp]).to_string();
    let body = String::from_utf8_lossy(&buf[hp + 4..]).to_string();
    let code = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse::<u16>().ok())
        .unwrap_or(0);
    if code == 0 {
        return Err("响应状态行解析失败".into());
    }
    Ok((code, body))
}

/// 带状态码检查的 GET，返回 JSON 文本
pub fn get(ip: &str, path: &str, timeout_ms: u64) -> Result<String, String> {
    let (code, body) = http(ip, path, "GET", None, timeout_ms)?;
    if code >= 400 {
        return Err(format!("HTTP {} {}", code, body.trim()));
    }
    Ok(body)
}

/// PATCH JSON
pub fn patch(ip: &str, path: &str, json: &str, timeout_ms: u64) -> Result<(), String> {
    let (code, body) = http(ip, path, "PATCH", Some(json), timeout_ms)?;
    if code >= 400 {
        return Err(format!("HTTP {} {}", code, body.trim()));
    }
    Ok(())
}

pub fn tcp_open(ip: &str, timeout_ms: u64) -> bool {
    let addr: SocketAddr = match format!("{}:{}", ip, PORT).parse() {
        Ok(a) => a,
        Err(_) => return false,
    };
    TcpStream::connect_timeout(&addr, Duration::from_millis(timeout_ms)).is_ok()
}

// ---------- 极简 JSON ----------
fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

fn read_str(b: &[u8], i: usize) -> (String, usize) {
    // b[i] == '"'
    let mut out: Vec<u8> = Vec::new();
    let mut j = i + 1;
    while j < b.len() {
        if b[j] == b'\\' && j + 1 < b.len() {
            out.push(b[j + 1]);
            j += 2;
            continue;
        }
        if b[j] == b'"' {
            j += 1;
            break;
        }
        out.push(b[j]);
        j += 1;
    }
    (String::from_utf8_lossy(&out).to_string(), j)
}

/// 取 JSON 顶层字段的值（字符串/数字/布尔都转成 String）
pub fn jget(json: &str, key: &str) -> Option<String> {
    let b = json.as_bytes();
    let mut depth = 0i32;
    let mut i = 0usize;
    while i < b.len() {
        match b[i] {
            b'{' | b'[' => {
                depth += 1;
                i += 1;
            }
            b'}' | b']' => {
                depth -= 1;
                i += 1;
            }
            b'"' => {
                let (s, end) = read_str(b, i);
                i = end;
                let mut j = i;
                while j < b.len() && b[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < b.len() && b[j] == b':' {
                    if depth == 1 && s == key {
                        let mut k = j + 1;
                        while k < b.len() && b[k].is_ascii_whitespace() {
                            k += 1;
                        }
                        if k >= b.len() {
                            return None;
                        }
                        if b[k] == b'"' {
                            let (v, _) = read_str(b, k);
                            return Some(v);
                        }
                        let mut m = k;
                        while m < b.len() && !matches!(b[m], b',' | b'}' | b']') {
                            m += 1;
                        }
                        let v = String::from_utf8_lossy(&b[k..m]).trim().to_string();
                        if v.is_empty() || v == "null" {
                            return None;
                        }
                        return Some(v);
                    }
                    i = j + 1;
                }
            }
            _ => {
                i += 1;
            }
        }
    }
    None
}

/// 依次尝试多个字段名
pub fn jpick(json: &str, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(v) = jget(json, k) {
            if !v.trim().is_empty() {
                return Some(v);
            }
        }
    }
    None
}

// ---------- 扫描 ----------
/// 本机所有 IPv4 网段，形如 "192.168.95."
pub fn local_subnets() -> Vec<String> {
    let out = hidden(&["ipconfig"]);
    let mut v: Vec<String> = Vec::new();
    for line in String::from_utf8_lossy(&out).lines() {
        if !line.contains("IPv4") {
            continue;
        }
        let pos = match line.rfind(':') {
            Some(p) => p,
            None => continue,
        };
        let ip = line[pos + 1..].trim();
        let parts: Vec<&str> = ip.split('.').collect();
        if parts.len() != 4 || !parts.iter().all(|p| p.parse::<u8>().is_ok()) {
            continue;
        }
        let a: u8 = parts[0].parse().unwrap_or(0);
        if a == 127 || a == 169 {
            continue;
        }
        let base = format!("{}.{}.{}.", parts[0], parts[1], parts[2]);
        if !v.contains(&base) {
            v.push(base);
        }
    }
    v
}

/// 扫描一个网段的 62587 端口，返回命中的 IP（已排序）
pub fn scan_subnet(base: &str, timeout_ms: u64) -> Vec<String> {
    use std::sync::Mutex;
    let found: Mutex<Vec<String>> = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for n in 1..=254u16 {
            let ip = format!("{}{}", base, n);
            let found = &found;
            let r = std::thread::Builder::new().stack_size(64 * 1024).spawn_scoped(s, move || {
                if tcp_open(&ip, timeout_ms) {
                    if let Ok(mut g) = found.lock() {
                        g.push(ip);
                    }
                }
            });
            if r.is_err() {
                // 线程起不来就退化成串行
                let ip2 = format!("{}{}", base, n);
                if tcp_open(&ip2, timeout_ms) {
                    if let Ok(mut g) = found.lock() {
                        g.push(ip2);
                    }
                }
            }
        }
    });
    let mut v = found.lock().map(|g| g.clone()).unwrap_or_default();
    v.sort_by_key(|ip| {
        ip.split('.')
            .last()
            .and_then(|x| x.parse::<u16>().ok())
            .unwrap_or(0)
    });
    v
}

// ---------- WiFi ----------
/// 返回 (SSID, 信道)。信道 0 表示读不到。
/// 优先用 WlanAPI（不受系统语言影响），失败再退回解析 netsh 输出。
pub fn wifi_info() -> (String, i32) {
    let b = hidden(&["netsh", "wlan", "show", "interfaces"]);
    let mut ssid = String::new();
    let mut ch = 0i32;
    // "信道" 的 GBK / UTF-8 两种编码都匹配，避免依赖代码页
    let ch_gbk: &[u8] = &[0xD0, 0xC5, 0xB5, 0xC0];
    let ch_utf8: &[u8] = "信道".as_bytes();
    for line in b.split(|&c| c == b'\n') {
        let colon = match line.iter().rposition(|&c| c == b':') {
            Some(p) => p,
            None => continue,
        };
        let key = &line[..colon];
        let val = String::from_utf8_lossy(&line[colon + 1..]).trim().to_string();
        if contains(key, b"SSID") && !contains(key, b"BSSID") {
            if ssid.is_empty() && !val.is_empty() {
                ssid = val;
            }
        } else if contains(key, b"Channel") || contains(key, ch_gbk) || contains(key, ch_utf8) {
            if ch == 0 {
                ch = val.parse().unwrap_or(0);
            }
        }
    }

    // netsh 在非简体中文系统上字段名对不上，用 API 补一遍
    if ssid.is_empty() {
        ssid = wifi_ssid_api();
    }
    if ch == 0 {
        ch = wifi_channel_api();
    }
    (ssid, ch)
}

// ---------- MAC ----------
pub fn mac_of(ip: &str) -> String {
    let parts: Vec<u8> = ip.split('.').filter_map(|p| p.parse::<u8>().ok()).collect();
    if parts.len() != 4 {
        return String::new();
    }
    let dest = u32::from_ne_bytes([parts[0], parts[1], parts[2], parts[3]]);
    let mut mac = [0u8; 6];
    let mut len = 6u32;
    let r = unsafe { SendARP(dest, 0, mac.as_mut_ptr(), &mut len) };
    if r != 0 || len != 6 {
        // 退路：解析 arp -a
        let out = hidden(&["arp", "-a", ip]);
        let txt = String::from_utf8_lossy(&out).to_string();
        for tok in txt.split_whitespace() {
            let t = tok.replace('-', ":");
            let p: Vec<&str> = t.split(':').collect();
            if p.len() == 6 && p.iter().all(|x| x.len() == 2 && x.chars().all(|c| c.is_ascii_hexdigit())) {
                return t.to_lowercase();
            }
        }
        return String::new();
    }
    format!(
        "{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
        mac[0], mac[1], mac[2], mac[3], mac[4], mac[5]
    )
}

pub fn is_mac(s: &str) -> bool {
    let p: Vec<&str> = s.split(':').collect();
    p.len() == 6 && p.iter().all(|x| x.len() == 2 && x.chars().all(|c| c.is_ascii_hexdigit()))
}
