// ESPectre 控制台 —— 单文件零依赖 GUI
// 一键切换玩法 A/B、显示双板与网络状态、打开网页工具
//
// 两个版本：
//   默认（有图版）  : 直接 build.bat，右侧嵌入背景图，窗口 980x640
//   no_bg（无图版）  : build-nobg.bat，编译时加 --cfg no_bg，
//                      不嵌入任何图片，窗口收窄到面板宽度 580x640
#![windows_subsystem = "windows"]
#![allow(non_snake_case, non_camel_case_types, unused)]

mod net;
mod win;
use win::*;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Duration;

// ---------- 配色：Windows 原生黑白 ----------
const C_PANEL: u32 = rgb(0xFF, 0xFF, 0xFF);
const C_CARD: u32 = rgb(0xFF, 0xFF, 0xFF);
const C_BD: u32 = rgb(0xE0, 0xE0, 0xE0);
const C_TEXT: u32 = rgb(0x00, 0x00, 0x00);
const C_TEXT2: u32 = rgb(0x59, 0x59, 0x59);
const C_TEXT3: u32 = rgb(0xA6, 0xA6, 0xA6);
const C_BTN: u32 = rgb(0xF3, 0xF3, 0xF3);
const C_BTN_HI: u32 = rgb(0xE6, 0xE6, 0xE6);
const C_BTN_DN: u32 = rgb(0xD6, 0xD6, 0xD6);
const C_BTN_BD: u32 = rgb(0xD0, 0xD0, 0xD0);
const C_BLACK: u32 = rgb(0x00, 0x00, 0x00);
const C_BLACK_HI: u32 = rgb(0x33, 0x33, 0x33);
const C_WHITE: u32 = rgb(0xFF, 0xFF, 0xFF);
const C_LOG: u32 = rgb(0xFA, 0xFA, 0xFA);
// 仅用于状态圆点与必要的告警文字
const C_GREEN: u32 = rgb(0x10, 0x7C, 0x10);
const C_RED: u32 = rgb(0xC4, 0x2B, 0x1C);
const C_YELLOW: u32 = rgb(0xB8, 0x6E, 0x00);

// ---------- 逻辑布局（96 DPI 基准，实际按 scale 放大）----------
#[cfg(not(no_bg))]
const WIN_W: i32 = 980; // 有图版：左侧面板 + 右侧背景图
#[cfg(no_bg)]
const WIN_W: i32 = 580; // 无图版：只有左侧面板
const WIN_H: i32 = 640;
const PANEL_W: i32 = 580;

const BTN_SWITCH: i32 = 1;
const BTN_SCAN: i32 = 2;
const BTN_REFRESH: i32 = 3;
const BTN_MONITOR: i32 = 4;
const BTN_GAME: i32 = 5;
const BTN_THEREMIN: i32 = 6;
const BTN_CSI: i32 = 7;

// 背景图只在有图版编译进来；无图版连 bg.bmp 都不读，exe 体积小一半
#[cfg(not(no_bg))]
static BG_BMP: &[u8] = include_bytes!("bg.bmp");

// ---------- 全局 ----------
static STATE: Mutex<Option<State>> = Mutex::new(None);
static FONTS: Mutex<Option<Fonts>> = Mutex::new(None);
static HWND_MAIN: AtomicIsize = AtomicIsize::new(0);
static SCALE_MILLI: AtomicU32 = AtomicU32::new(1000);
static BG: OnceLock<Option<BgImage>> = OnceLock::new();

unsafe impl Sync for BgImage {}
unsafe impl Send for BgImage {}

#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(st: *mut SYSTEMTIME);
}

#[repr(C)]
#[derive(Default)]
struct SYSTEMTIME {
    wYear: u16,
    wMonth: u16,
    wDayOfWeek: u16,
    wDay: u16,
    wHour: u16,
    wMinute: u16,
    wSecond: u16,
    wMilliseconds: u16,
}

struct Fonts {
    title: HFONT,
    sub: HFONT,
    head: HFONT,
    body: HFONT,
    small: HFONT,
    btn: HFONT,
    mono: HFONT,
}

#[derive(Clone, Default)]
struct Board {
    ip: String,
    online: bool,
    name: String,
    fw: String,
    mac: String,
    ssid: String,
    channel: String,
    band: String,
    rssi: String,
    ready: String,
    mode: String,
    target: String,
    threshold: String,
    pps: String,
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Unknown,
    Parallel,
    Direct,
    Mixed,
}

struct Btn {
    id: i32,
    r: RECT,
    label: String,
    primary: bool,
}

struct State {
    a: Board,
    b: Board,
    wifi_ssid: String,
    wifi_ch: i32,
    mode: Mode,
    busy: bool,
    busy_msg: String,
    logs: Vec<String>,
    hover: i32,
    down: i32,
    btns: Vec<Btn>,
}

impl State {
    fn new() -> State {
        State {
            a: Board::default(),
            b: Board::default(),
            wifi_ssid: String::new(),
            wifi_ch: 0,
            mode: Mode::Unknown,
            busy: false,
            busy_msg: String::new(),
            logs: Vec::new(),
            hover: -1,
            down: -1,
            btns: Vec::new(),
        }
    }
}

struct Cfg {
    a: String,
    b: String,
    a_mac: String,
    b_mac: String,
}

fn scale() -> f64 {
    SCALE_MILLI.load(Ordering::Relaxed) as f64 / 1000.0
}

fn px(v: i32) -> i32 {
    (v as f64 * scale()).round() as i32
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut g: MutexGuard<Option<State>> = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let st = g.get_or_insert_with(State::new);
    f(st)
}

fn repaint() {
    let h = HWND_MAIN.load(Ordering::Relaxed);
    if h != 0 {
        unsafe {
            PostMessageW(h, WM_REPAINT, 0, 0);
        }
    }
}

fn now_hms() -> String {
    let mut st = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut st) };
    format!("{:02}:{:02}:{:02}", st.wHour, st.wMinute, st.wSecond)
}

fn log(msg: &str) {
    let line = format!("{}  {}", now_hms(), msg);
    with_state(|s| {
        s.logs.push(line);
        if s.logs.len() > 60 {
            let n = s.logs.len() - 60;
            s.logs.drain(0..n);
        }
    });
    repaint();
}

fn set_busy(b: bool, msg: &str) {
    with_state(|s| {
        s.busy = b;
        s.busy_msg = msg.to_string();
    });
    repaint();
}

fn spawn<F: FnOnce() + Send + 'static>(f: F) {
    let _ = std::thread::Builder::new().stack_size(1024 * 1024).spawn(f);
}

// ---------- 配置 ----------
fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|x| x.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn cfg_path() -> PathBuf {
    exe_dir().join("devices.json")
}

fn load_cfg() -> Cfg {
    let mut c = Cfg {
        a: String::new(),
        b: String::new(),
        a_mac: String::new(),
        b_mac: String::new(),
    };
    if let Ok(txt) = std::fs::read_to_string(cfg_path()) {
        c.a = net::jget(&txt, "a").unwrap_or_default();
        c.b = net::jget(&txt, "b").unwrap_or_default();
        c.a_mac = net::jget(&txt, "a_mac").unwrap_or_default();
        c.b_mac = net::jget(&txt, "b_mac").unwrap_or_default();
    }
    c
}

fn save_cfg(c: &Cfg) {
    let s = format!(
        "{{\n  \"a\": \"{}\",\n  \"b\": \"{}\",\n  \"a_mac\": \"{}\",\n  \"b_mac\": \"{}\"\n}}\n",
        c.a, c.b, c.a_mac, c.b_mac
    );
    let _ = std::fs::write(cfg_path(), s);
}

// ---------- 设备信息 ----------
fn fetch_board(ip: &str) -> Board {
    let mut b = Board::default();
    b.ip = ip.to_string();
    if ip.trim().is_empty() {
        b.name = "未登记".into();
        return b;
    }
    if !net::tcp_open(ip, 800) {
        b.name = "离线".into();
        return b;
    }
    if let Ok(j) = net::get(ip, "/device", 3000) {
        b.name = net::jpick(&j, &["name", "device_name", "hostname", "model"]).unwrap_or_else(|| "?".into());
        b.fw = net::jpick(&j, &["firmware", "version", "app_version", "sw_version"]).unwrap_or_else(|| "?".into());
    }
    if let Ok(j) = net::get(ip, "/wifi", 3000) {
        b.ssid = net::jpick(&j, &["ssid"]).unwrap_or_else(|| "?".into());
        b.channel = net::jpick(&j, &["channel"]).unwrap_or_else(|| "?".into());
        b.band = net::jpick(&j, &["band"]).unwrap_or_else(|| "?".into());
        b.rssi = net::jpick(&j, &["rssi_dbm", "rssi"]).unwrap_or_else(|| "?".into());
    }
    match net::get(ip, "/sensing", 3000) {
        Ok(j) => {
            b.online = true;
            b.ready = net::jpick(&j, &["ready"]).unwrap_or_else(|| "?".into());
            b.mode = net::jpick(&j, &["traffic_generator_mode"]).unwrap_or_else(|| "?".into());
            b.target = net::jpick(&j, &["traffic_generator_target_mac"]).unwrap_or_else(|| "?".into());
            b.threshold = net::jpick(&j, &["threshold"]).unwrap_or_else(|| "?".into());
            b.pps = net::jpick(&j, &["csi_target_pps"]).unwrap_or_else(|| "?".into());
        }
        Err(_) => {
            b.name = "离线".into();
        }
    }
    if b.mac.is_empty() {
        b.mac = net::mac_of(ip);
    }
    b
}

fn detect_mode(a: &Board, b: &Board) -> Mode {
    if !(a.online && b.online) {
        return Mode::Unknown;
    }
    if a.mode == "ping" && b.mode == "ping" {
        Mode::Parallel
    } else if a.mode == "wifi_raw" && b.mode == "external" {
        Mode::Direct
    } else {
        Mode::Mixed
    }
}

fn refresh_all() {
    let cfg = load_cfg();
    let (ssid, ch) = net::wifi_info();
    let a = fetch_board(&cfg.a);
    let b = fetch_board(&cfg.b);
    with_state(|s| {
        s.wifi_ssid = ssid;
        s.wifi_ch = ch;
        s.a = a;
        s.b = b;
        s.mode = detect_mode(&s.a, &s.b);
    });
    repaint();
}

// ---------- 扫描与登记 ----------
fn scan_devices() -> Vec<Board> {
    let subs = net::local_subnets();
    let mut ips: Vec<String> = Vec::new();
    for base in &subs {
        for ip in net::scan_subnet(base, 700) {
            if !ips.contains(&ip) {
                ips.push(ip);
            }
        }
    }
    ips.iter().map(|ip| fetch_board(ip)).collect()
}

fn ipnum(ip: &str) -> u32 {
    let p: Vec<u32> = ip.split('.').filter_map(|x| x.parse().ok()).collect();
    if p.len() != 4 {
        return u32::MAX;
    }
    (p[0] << 24) | (p[1] << 16) | (p[2] << 8) | p[3]
}

fn register(devs: &[Board]) -> Option<(String, String)> {
    if devs.is_empty() {
        return None;
    }
    let mut ia = String::new();
    let mut ib = String::new();
    for d in devs {
        if d.name.contains("5cb4d5") {
            ia = d.ip.clone();
        } else if d.name.contains("0255d6") {
            ib = d.ip.clone();
        }
    }
    if ia.is_empty() || ib.is_empty() {
        let mut rest: Vec<&Board> = devs.iter().filter(|d| d.ip != ia && d.ip != ib).collect();
        rest.sort_by_key(|d| ipnum(&d.ip));
        if ia.is_empty() && !rest.is_empty() {
            ia = rest.remove(0).ip.clone();
        }
        if ib.is_empty() && !rest.is_empty() {
            ib = rest.remove(0).ip.clone();
        }
    }
    if ia.is_empty() || ib.is_empty() || ia == ib {
        return None;
    }
    Some((ia, ib))
}

fn do_scan() {
    set_busy(true, "正在扫描局域网…");
    log("扫描 62587 端口查找 ESPectre 板子…");
    let subs = net::local_subnets();
    if subs.is_empty() {
        log("没检测到局域网连接，先连上 2.4G 热点");
    } else {
        log(&format!("本机网段 {}", subs.join(", ")));
    }
    let devs = scan_devices();
    if devs.is_empty() {
        log("一块板都没找到。检查：板子上电 / 热点是 2.4G / 电脑连同一个热点 / 关掉设备隔离");
    } else {
        for d in &devs {
            log(&format!("发现 {}  {}  {}", d.ip, d.name, if d.online { "在线" } else { "异常" }));
        }
        if let Some((ia, ib)) = register(&devs) {
            let mut cfg = load_cfg();
            cfg.a = ia.clone();
            cfg.b = ib.clone();
            cfg.a_mac = net::mac_of(&ia);
            cfg.b_mac = net::mac_of(&ib);
            save_cfg(&cfg);
            log(&format!("登记完成  板A={}  板B={}", ia, ib));
        } else if devs.len() == 1 {
            log("只找到 1 块板，双板玩法需要两块");
        } else {
            log("设备数量异常，没法自动分配 A/B");
        }
    }
    refresh_all();
    set_busy(false, "");
}

// ---------- 模式切换 ----------
fn do_parallel(cfg: &Cfg) -> Result<(), String> {
    net::patch(
        &cfg.a,
        "/sensing",
        "{\"traffic_generator_mode\":\"ping\",\"traffic_generator_target_mac\":\"auto\"}",
        5000,
    )?;
    net::patch(&cfg.b, "/sensing", "{\"traffic_generator_mode\":\"ping\"}", 5000)?;
    Ok(())
}

fn do_direct(cfg: &Cfg) -> Result<(), String> {
    let mut mac = cfg.b_mac.clone();
    if !net::is_mac(&mac) {
        mac = net::mac_of(&cfg.b);
    }
    if !net::is_mac(&mac) {
        return Err("查不到板 B 的 MAC，无法直连".into());
    }
    let amac = net::mac_of(&cfg.a);
    if !amac.is_empty() && amac == mac {
        return Err("拿到的 MAC 是板 A 自己的，不对".into());
    }
    let ja = format!(
        "{{\"traffic_generator_mode\":\"wifi_raw\",\"traffic_generator_target_mac\":\"{}\"}}",
        mac
    );
    net::patch(&cfg.a, "/sensing", &ja, 5000)?;
    net::patch(&cfg.b, "/sensing", "{\"traffic_generator_mode\":\"external\"}", 5000)?;

    let mut c = load_cfg();
    c.b_mac = mac;
    if !amac.is_empty() {
        c.a_mac = amac;
    }
    save_cfg(&c);
    Ok(())
}

fn do_switch() {
    set_busy(true, "正在切换模式…");
    log("读取当前状态…");
    refresh_all();
    let mut cfg = load_cfg();
    let (a_on, b_on) = with_state(|s| (s.a.online, s.b.online));

    if !(a_on && b_on) {
        log("有板子不在线，先扫描局域网…");
        let devs = scan_devices();
        match register(&devs) {
            Some((ia, ib)) => {
                cfg.a = ia.clone();
                cfg.b = ib.clone();
                cfg.a_mac = net::mac_of(&ia);
                cfg.b_mac = net::mac_of(&ib);
                save_cfg(&cfg);
                log(&format!("已重新登记  A={}  B={}", ia, ib));
            }
            None => {
                log("找不到两块在线的板，切换取消");
                set_busy(false, "");
                return;
            }
        }
    }

    let cur = with_state(|s| s.mode);
    let to_direct = cur != Mode::Direct;
    let r = if to_direct { do_direct(&cfg) } else { do_parallel(&cfg) };
    match r {
        Ok(_) => {
            log(if to_direct {
                "已切到玩法 B（双板直连）：A 供信号，B 只听"
            } else {
                "已切到玩法 A（并行）：两块板各自独立"
            });
            log("等待板子生效…");
            std::thread::sleep(Duration::from_secs(3));
            refresh_all();
            let now = with_state(|s| s.mode);
            if now == Mode::Mixed || now == Mode::Unknown {
                log("模式没生效，请再点一次切换");
            } else {
                log("切换完成");
            }
        }
        Err(e) => log(&format!("切换失败：{}", e)),
    }
    set_busy(false, "");
}

// ---------- 打开网页工具 ----------
fn find_browser() -> Option<String> {
    let pf = std::env::var("ProgramFiles").unwrap_or_default();
    let pf86 = std::env::var("ProgramFiles(x86)").unwrap_or_default();
    let la = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let cands = [
        format!("{}\\Google\\Chrome\\Application\\chrome.exe", pf),
        format!("{}\\Google\\Chrome\\Application\\chrome.exe", pf86),
        format!("{}\\Google\\Chrome\\Application\\chrome.exe", la),
        format!("{}\\Microsoft\\Edge\\Application\\msedge.exe", pf86),
        format!("{}\\Microsoft\\Edge\\Application\\msedge.exe", pf),
    ];
    cands.into_iter().find(|p| Path::new(p).exists())
}

fn open_browser(url: &str) {
    if let Some(p) = find_browser() {
        if Command::new(&p).args(["--new-window", url]).spawn().is_ok() {
            return;
        }
    }
    unsafe {
        let op = wide("open");
        let u = wide(url);
        ShellExecuteW(0, op.as_ptr(), u.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL);
    }
}

fn open_tool(path: &str) {
    let ip = with_state(|s| {
        if s.a.online {
            s.a.ip.clone()
        } else if s.b.online {
            s.b.ip.clone()
        } else {
            String::new()
        }
    });
    if ip.is_empty() {
        log("没有在线的板子，先点「扫描设备」");
        return;
    }
    let url = format!("https://espectre.dev{}?target={}", path, ip);
    open_browser(&url);
    log(&format!("已打开 {}", path));
}

// ---------- 启动 ----------
fn startup() {
    set_busy(true, "正在启动…");
    log("ESPectre 控制台启动");
    let cfg = load_cfg();
    if cfg.a.is_empty() || cfg.b.is_empty() {
        log("首次运行，扫描局域网找板子…");
        let devs = scan_devices();
        if devs.is_empty() {
            log("没找到板子。请确认：电脑连的是 2.4G 手机热点，板子已上电");
        } else if let Some((ia, ib)) = register(&devs) {
            let mut c = cfg;
            c.a = ia.clone();
            c.b = ib.clone();
            c.a_mac = net::mac_of(&ia);
            c.b_mac = net::mac_of(&ib);
            save_cfg(&c);
            log(&format!("登记完成  A={}  B={}", ia, ib));
        }
    }
    refresh_all();
    set_busy(false, "");
}

// ---------- 绘制 ----------
unsafe fn mkfont(size: f64, weight: i32, face: &str) -> HFONT {
    let w = wide(face);
    CreateFontW(
        -(size * scale()).round() as i32,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        0,
        0,
        CLEARTYPE_QUALITY,
        DEFAULT_PITCH,
        w.as_ptr(),
    )
}

unsafe fn init_fonts() {
    let ui = "Microsoft YaHei UI";
    let f = Fonts {
        title: mkfont(22.0, 600, ui),
        sub: mkfont(12.0, 400, ui),
        head: mkfont(14.0, 600, ui),
        body: mkfont(12.5, 400, ui),
        small: mkfont(11.5, 400, ui),
        btn: mkfont(13.0, 600, ui),
        mono: mkfont(12.5, 400, "Consolas"),
    };
    *FONTS.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
}

fn init_btns() {
    let defs: [(i32, i32, i32, i32, i32, &str, bool); 7] = [
        (BTN_SWITCH, 24, 466, 212, 44, "一键切换模式", true),
        (BTN_SCAN, 246, 466, 150, 44, "扫描设备", false),
        (BTN_REFRESH, 406, 466, 150, 44, "刷新状态", false),
        (BTN_MONITOR, 24, 520, 124, 36, "Monitor", false),
        (BTN_GAME, 160, 520, 124, 36, "Motion Game", false),
        (BTN_THEREMIN, 296, 520, 124, 36, "Theremin", false),
        (BTN_CSI, 432, 520, 124, 36, "CSI 曲线", false),
    ];
    with_state(|s| {
        s.btns = defs
            .iter()
            .map(|d| Btn {
                id: d.0,
                r: rc(px(d.1), px(d.2), px(d.1 + d.3), px(d.2 + d.4)),
                label: d.5.to_string(),
                primary: d.6,
            })
            .collect();
    });
}

const F_L: u32 = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
const F_C: u32 = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
const F_LE: u32 = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX;

unsafe fn draw_net_bar(hdc: HDC, f: &Fonts, st: &State) {
    let r = rc(px(24), px(86), px(556), px(128));
    fill_rrect(hdc, r, C_CARD, C_BD, px(4));
    let y = r.top;
    let h = r.bottom - r.top;
    draw_text(hdc, f.small, "网络", rc(r.left + px(16), y, r.left + px(60), y + h), C_TEXT2, F_L);

    let (txt, dot, txtc) = if st.wifi_ssid.is_empty() {
        ("未连接 WiFi".to_string(), C_YELLOW, C_TEXT)
    } else if st.wifi_ch == 0 {
        (format!("{}  ·  读不到信道", st.wifi_ssid), C_YELLOW, C_TEXT)
    } else if st.wifi_ch <= 14 {
        (format!("{}  ·  信道 {}  ·  2.4GHz", st.wifi_ssid, st.wifi_ch), C_GREEN, C_TEXT)
    } else {
        (
            format!("{}  ·  信道 {}  ·  5GHz，ESP32 连不上", st.wifi_ssid, st.wifi_ch),
            C_RED,
            C_RED,
        )
    };
    fill_dot(hdc, r.left + px(66), y + h / 2, px(4), dot);
    draw_text(hdc, f.body, &txt, rc(r.left + px(78), y, r.right - px(12), y + h), txtc, F_LE);
}

unsafe fn draw_board(hdc: HDC, f: &Fonts, top: i32, tag: &str, b: &Board) {
    let r = rc(px(24), px(top), px(556), px(top + 128));
    fill_rrect(hdc, r, C_CARD, C_BD, px(4));

    let x = r.left + px(16);
    let y0 = r.top + px(11);
    let lh = px(21);

    draw_text(hdc, f.head, tag, rc(x, y0, x + px(52), y0 + lh), C_TEXT, F_L);
    draw_text(
        hdc,
        f.mono,
        if b.ip.is_empty() { "— — —" } else { &b.ip },
        rc(x + px(50), y0, x + px(200), y0 + lh),
        C_TEXT,
        F_L,
    );
    let (dc, dt) = if b.online {
        (C_GREEN, "在线")
    } else if b.ip.is_empty() {
        (C_TEXT3, "未登记")
    } else {
        (C_RED, "离线")
    };
    fill_dot(hdc, r.right - px(56), y0 + lh / 2, px(4), dc);
    draw_text(hdc, f.small, dt, rc(r.right - px(52), y0, r.right - px(14), y0 + lh), C_TEXT2, F_L);

    let lines: [(String, u32); 4] = if b.online {
        [
            (
                format!("{}   固件 {}   MAC {}", b.name, b.fw, if b.mac.is_empty() { "?" } else { &b.mac }),
                C_TEXT2,
            ),
            (
                format!("WiFi {}   信道 {}   {}   RSSI {} dBm", b.ssid, b.channel, b.band, b.rssi),
                C_TEXT,
            ),
            (format!("模式 {}  →  {}", b.mode, b.target), C_TEXT),
            (
                format!("ready {}   阈值 {}   {} pps", b.ready, b.threshold, b.pps),
                C_TEXT2,
            ),
        ]
    } else if b.ip.is_empty() {
        [
            ("尚未登记地址".to_string(), C_TEXT),
            ("点「扫描设备」自动查找并登记两块板".to_string(), C_TEXT2),
            (String::new(), C_TEXT2),
            (String::new(), C_TEXT2),
        ]
    } else {
        [
            (format!("{} 连不上", b.ip), C_RED),
            ("板子没上电，或热点重开后 IP 变了".to_string(), C_TEXT2),
            ("点「扫描设备」重新查找".to_string(), C_TEXT2),
            (String::new(), C_TEXT2),
        ]
    };

    for (i, (t, c)) in lines.iter().enumerate() {
        if t.is_empty() {
            continue;
        }
        let y = y0 + px(24) + lh * i as i32;
        draw_text(hdc, f.body, t, rc(x, y, r.right - px(14), y + lh), *c, F_LE);
    }
}

unsafe fn draw_mode(hdc: HDC, f: &Fonts, st: &State) {
    let r = rc(px(24), px(410), px(556), px(456));
    let (txt, dot, sub) = match st.mode {
        Mode::Parallel => ("并行模式（玩法 A）", C_GREEN, "两块板各自独立，互不依赖"),
        Mode::Direct => ("双板直连（玩法 B）", C_BLACK, "A 供信号，B 只听；A 掉线 B 立刻归零"),
        Mode::Mixed => ("混合状态", C_YELLOW, "两块板模式不一致，建议点切换重来"),
        Mode::Unknown => ("状态未知", C_TEXT3, "板子不在线或尚未登记"),
    };
    fill_rrect(hdc, r, C_CARD, C_BLACK, px(4));
    let mid = (r.top + r.bottom) / 2;
    fill_dot(hdc, r.left + px(20), mid, px(4), dot);
    draw_text(hdc, f.head, txt, rc(r.left + px(34), r.top, r.left + px(230), r.bottom), C_TEXT, F_L);
    draw_text(
        hdc,
        f.small,
        sub,
        rc(r.left + px(232), r.top, r.right - px(14), r.bottom),
        C_TEXT2,
        F_LE,
    );
}

unsafe fn draw_btn(hdc: HDC, f: &Fonts, b: &Btn, st: &State) {
    let (fill, bd, tc) = if st.busy {
        (C_WHITE, C_BD, C_TEXT3)
    } else if b.primary {
        if st.down == b.id {
            (C_BLACK, C_BLACK, C_WHITE)
        } else if st.hover == b.id {
            (C_BLACK_HI, C_BLACK_HI, C_WHITE)
        } else {
            (C_BLACK, C_BLACK, C_WHITE)
        }
    } else if st.down == b.id {
        (C_BTN_DN, C_BTN_BD, C_TEXT)
    } else if st.hover == b.id {
        (C_BTN_HI, C_BTN_BD, C_TEXT)
    } else {
        (C_BTN, C_BTN_BD, C_TEXT)
    };
    fill_rrect(hdc, b.r, fill, bd, px(4));
    draw_text(hdc, f.btn, &b.label, b.r, tc, F_C);
}

unsafe fn draw_logs(hdc: HDC, f: &Fonts, st: &State) {
    let r = rc(px(24), px(566), px(556), px(624));
    fill_rrect(hdc, r, C_LOG, C_BD, px(4));
    let lh = px(17);
    let n = st.logs.len();
    let start = n.saturating_sub(3);
    for (i, line) in st.logs[start..].iter().enumerate() {
        let y = r.top + px(5) + lh * i as i32;
        let last = i == (n - start).saturating_sub(1);
        draw_text(
            hdc,
            f.small,
            line,
            rc(r.left + px(14), y, r.right - px(12), y + lh),
            if last { C_TEXT } else { C_TEXT2 },
            F_LE,
        );
    }
    if st.busy && !st.busy_msg.is_empty() {
        draw_text(
            hdc,
            f.small,
            &st.busy_msg,
            rc(r.left + px(14), r.top - px(20), r.right - px(12), r.top),
            C_TEXT,
            F_LE,
        );
    }
}

unsafe fn draw_all(hdc: HDC, w: i32, h: i32) {
    // 面板底色（有图版只铺到 PANEL_W，无图版铺满整个窗口）
    let br = CreateSolidBrush(C_PANEL);
    #[cfg(not(no_bg))]
    let r = rc(0, 0, px(PANEL_W), h);
    #[cfg(no_bg)]
    let r = rc(0, 0, w, h);
    SelectObject(hdc, br as HGDIOBJ);
    Rectangle(hdc, r.left, r.top, r.right, r.bottom);
    DeleteObject(br as HGDIOBJ);

    // 右侧背景图 + 分隔线：仅有图版
    #[cfg(not(no_bg))]
    {
        if let Some(Some(bg)) = BG.get() {
            bg.draw(hdc, rc(px(PANEL_W), 0, w, h));
        }
        let pen = CreatePen(0, px(1).max(1), C_BLACK);
        let op = SelectObject(hdc, pen as HGDIOBJ);
        Rectangle(hdc, px(PANEL_W) - px(1), 0, px(PANEL_W) + px(1), h);
        SelectObject(hdc, op);
        DeleteObject(pen as HGDIOBJ);
    }

    let g = FONTS.lock().unwrap_or_else(|e| e.into_inner());
    let f = match g.as_ref() {
        Some(f) => f,
        None => return,
    };

    draw_text(hdc, f.title, "ESPectre 控制台", rc(px(24), px(20), px(400), px(54)), C_TEXT, F_L);
    draw_text(
        hdc,
        f.sub,
        "WiFi CSI 人体运动感知  ·  双板演示",
        rc(px(24), px(56), px(400), px(76)),
        C_TEXT2,
        F_L,
    );

    let mut g2 = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let st = match g2.as_mut() {
        Some(s) => s,
        None => return,
    };

    draw_net_bar(hdc, f, st);
    draw_board(hdc, f, 138, "板 A", &st.a);
    draw_board(hdc, f, 274, "板 B", &st.b);
    draw_mode(hdc, f, st);
    for b in &st.btns {
        draw_btn(hdc, f, b, st);
    }
    draw_logs(hdc, f, st);
}

unsafe fn paint(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut cr);
    let w = cr.right - cr.left;
    let h = cr.bottom - cr.top;
    if w > 0 && h > 0 {
        let mdc = CreateCompatibleDC(hdc);
        let bmp = CreateCompatibleBitmap(hdc, w, h);
        let old = SelectObject(mdc, bmp as HGDIOBJ);
        draw_all(mdc, w, h);
        BitBlt(hdc, 0, 0, w, h, mdc, 0, 0, SRCCOPY);
        SelectObject(mdc, old);
        DeleteObject(bmp as HGDIOBJ);
        DeleteDC(mdc);
    }
    EndPaint(hwnd, &ps);
}

// ---------- 消息处理 ----------
fn hit_test(x: i32, y: i32) -> i32 {
    with_state(|s| {
        for b in &s.btns {
            if x >= b.r.left && x < b.r.right && y >= b.r.top && y < b.r.bottom {
                return b.id;
            }
        }
        -1
    })
}

fn on_action(id: i32) {
    let busy = with_state(|s| s.busy);
    if busy {
        return;
    }
    match id {
        BTN_SWITCH => spawn(do_switch),
        BTN_SCAN => spawn(do_scan),
        BTN_REFRESH => spawn(|| {
            set_busy(true, "正在刷新…");
            refresh_all();
            set_busy(false, "");
        }),
        BTN_MONITOR => open_tool("/tools/monitor/"),
        BTN_GAME => open_tool("/tools/game/"),
        BTN_THEREMIN => open_tool("/tools/theremin/"),
        BTN_CSI => open_tool("/tools/csi-visualizer/"),
        _ => {}
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            HWND_MAIN.store(hwnd, Ordering::Relaxed);
            let hdc = GetDC(0);
            let dpi = GetDeviceCaps(hdc, LOGPIXELSX);
            ReleaseDC(0, hdc);
            if dpi > 0 {
                SCALE_MILLI.store(((dpi as f64 / 96.0) * 1000.0) as u32, Ordering::Relaxed);
            }
            #[cfg(not(no_bg))]
            {
                BG.set(BgImage::from_bmp(BG_BMP)).ok();
            }
            init_fonts();
            init_btns();
            SetTimer(hwnd, 1, 2500, std::ptr::null_mut());
            spawn(startup);
            0
        }
        WM_PAINT => {
            paint(hwnd);
            0
        }
        WM_ERASEBKGND => 0,
        WM_REPAINT => {
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_TIMER => {
            let busy = with_state(|s| s.busy);
            if !busy {
                spawn(refresh_all);
            }
            0
        }
        WM_MOUSEMOVE => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let hit = hit_test(x, y);
            let old = with_state(|s| s.hover);
            if hit != old {
                with_state(|s| s.hover = hit);
                repaint();
            }
            let mut t = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut t);
            0
        }
        WM_MOUSELEAVE => {
            with_state(|s| s.hover = -1);
            repaint();
            0
        }
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let hit = hit_test(x, y);
            with_state(|s| s.down = hit);
            repaint();
            0
        }
        WM_LBUTTONUP => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let hit = hit_test(x, y);
            let down = with_state(|s| s.down);
            with_state(|s| s.down = -1);
            repaint();
            if hit >= 0 && hit == down {
                on_action(hit);
            }
            0
        }
        WM_DESTROY => {
            KillTimer(hwnd, 1);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn main() {
    unsafe {
        SetProcessDPIAware();
        // 必须先读 DPI 再算窗口尺寸，否则高缩放下内容会被裁掉
        let hdc0 = GetDC(0);
        let dpi = GetDeviceCaps(hdc0, LOGPIXELSX);
        ReleaseDC(0, hdc0);
        if dpi > 0 {
            SCALE_MILLI.store(((dpi as f64 / 96.0) * 1000.0) as u32, Ordering::Relaxed);
        }

        let hinst = GetModuleHandleW(std::ptr::null());
        let cls = wide("ESPectreConsoleClass");
        let mut wc: WNDCLASSEXW = std::mem::zeroed();
        wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
        wc.style = CS_HREDRAW | CS_VREDRAW;
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = hinst;
        wc.hIcon = LoadIconW(0, IDI_APPLICATION as LPCWSTR);
        wc.hCursor = LoadCursorW(0, IDC_ARROW as LPCWSTR);
        wc.lpszClassName = cls.as_ptr();
        wc.hIconSm = wc.hIcon;
        RegisterClassExW(&wc);

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut r = rc(0, 0, px(WIN_W), px(WIN_H));
        AdjustWindowRectEx(&mut r, style, 0, 0);
        let w = r.right - r.left;
        let h = r.bottom - r.top;
        let sx = GetSystemMetrics(SM_CXSCREEN);
        let sy = GetSystemMetrics(SM_CYSCREEN);
        let x = ((sx - w) / 2).max(0);
        let y = ((sy - h) / 2).max(0);

        let title = wide("ESPectre 控制台");
        let hwnd = CreateWindowExW(
            0, cls.as_ptr(), title.as_ptr(), style | WS_VISIBLE,
            x, y, w, h, 0, 0, hinst, std::ptr::null_mut(),
        );
        if hwnd == 0 {
            return;
        }
        ShowWindow(hwnd, SW_SHOWNORMAL);
        UpdateWindow(hwnd);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: LPCWSTR) -> HINSTANCE;
}
