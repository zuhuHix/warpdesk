use crate::config::{load_config, set_config_key, AppConfig, TargetCfg};
use std::collections::{HashMap, HashSet, VecDeque};
use std::env;
use std::ffi::OsStr;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::ptr;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

// ============================================================================
// Raw Win32 FFI (zero external crates — WH_KEYBOARD_LL + Tray + Window Control)
// ============================================================================

type HWND = isize;
type HHOOK = isize;
type HINSTANCE = isize;
type HICON = isize;
type HMENU = isize;
type HANDLE = isize;
type WPARAM = usize;
type LPARAM = isize;
type LRESULT = isize;
type BOOL = i32;
type UINT = u32;
type DWORD = u32;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const WH_KEYBOARD_LL: i32 = 13;
const WM_KEYDOWN: u32 = 0x0100;
const WM_SYSKEYDOWN: u32 = 0x0104;
const WM_COMMAND: u32 = 0x0111;
const WM_DESTROY: u32 = 0x0002;
const WM_CLOSE: u32 = 0x0010;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_APP_TRAY: u32 = 0x8001;
const WM_APP_CMD: u32 = 0x8002;
const WM_APP_REHOOK: u32 = 0x8003;
const WM_APP_NOTIFY: u32 = 0x8004;

const VK_SHIFT: i32 = 0x10;
const VK_CONTROL: i32 = 0x11;
const VK_MENU: i32 = 0x12;
const VK_LWIN: i32 = 0x5B;
const VK_RWIN: i32 = 0x5C;
const VK_Q: u32 = 0x51;
const VK_L: u32 = 0x4C;

const SW_MINIMIZE: i32 = 6;
const SW_RESTORE: i32 = 9;
const SW_SHOW: i32 = 5;

const NIM_ADD: DWORD = 0x0000_0000;
const NIM_MODIFY: DWORD = 0x0000_0001;
const NIM_DELETE: DWORD = 0x0000_0002;
const NIF_MESSAGE: UINT = 0x0000_0001;
const NIF_ICON: UINT = 0x0000_0002;
const NIF_TIP: UINT = 0x0000_0004;
const NIF_INFO: UINT = 0x0000_0010;
const NIIF_INFO: DWORD = 0x0000_0001;

const MF_STRING: UINT = 0x0000_0000;
const MF_SEPARATOR: UINT = 0x0000_0800;
const TPM_BOTTOMALIGN: UINT = 0x0020;
const TPM_LEFTALIGN: UINT = 0x0000;

const IDI_APPLICATION: usize = 32512;
const KEYEVENTF_KEYUP: DWORD = 0x0002;
const IPC_ADDR: &str = "127.0.0.1:47996";

// Tray menu command IDs
const CMD_FOCUS_BASE: usize = 1000;
const CMD_LOCAL: usize = 2001;
const CMD_MODE_AUTO: usize = 2002;
const CMD_MODE_SMOOTH: usize = 2003;
const CMD_MODE_LOW: usize = 2004;
const CMD_NETCHECK: usize = 2005;
const CMD_STOP_ALL: usize = 2006;
const CMD_CLEAR_PW: usize = 2007;
const CMD_QUIT: usize = 2099;

#[repr(C)]
struct KBDLLHOOKSTRUCT {
    vk_code: DWORD,
    scan_code: DWORD,
    flags: DWORD,
    time: DWORD,
    dw_extra_info: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
struct MSG {
    hwnd: HWND,
    message: UINT,
    w_param: WPARAM,
    l_param: LPARAM,
    time: DWORD,
    pt: POINT,
}

#[repr(C)]
struct WNDCLASSW {
    style: UINT,
    lpfn_wnd_proc: Option<unsafe extern "system" fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT>,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: HINSTANCE,
    h_icon: HICON,
    h_cursor: isize,
    hbr_background: isize,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
}

#[repr(C)]
struct NOTIFYICONDATAW {
    cb_size: DWORD,
    hwnd: HWND,
    u_id: UINT,
    u_flags: UINT,
    u_callback_message: UINT,
    h_icon: HICON,
    sz_tip: [u16; 128],
    dw_state: DWORD,
    dw_state_mask: DWORD,
    sz_info: [u16; 256],
    u_timeout_or_version: UINT,
    sz_info_title: [u16; 64],
    dw_info_flags: DWORD,
    guid_item: [u8; 16],
    h_balloon_icon: HICON,
}

#[link(name = "user32")]
extern "system" {
    fn SetWindowsHookExW(
        id_hook: i32,
        lpfn: unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT,
        hmod: HINSTANCE,
        dw_thread_id: DWORD,
    ) -> HHOOK;
    fn UnhookWindowsHookEx(hhk: HHOOK) -> BOOL;
    fn CallNextHookEx(hhk: HHOOK, n_code: i32, w_param: WPARAM, l_param: LPARAM) -> LRESULT;
    fn GetAsyncKeyState(v_key: i32) -> i16;
    fn RegisterClassW(lp_wnd_class: *const WNDCLASSW) -> u16;
    fn CreateWindowExW(
        dw_ex_style: DWORD,
        lp_class_name: *const u16,
        lp_window_name: *const u16,
        dw_style: DWORD,
        x: i32,
        y: i32,
        n_width: i32,
        n_height: i32,
        hwnd_parent: HWND,
        h_menu: HMENU,
        h_instance: HINSTANCE,
        lp_param: *const core::ffi::c_void,
    ) -> HWND;
    fn DefWindowProcW(hwnd: HWND, msg: UINT, w_param: WPARAM, l_param: LPARAM) -> LRESULT;
    fn GetMessageW(lp_msg: *mut MSG, hwnd: HWND, w_msg_filter_min: UINT, w_msg_filter_max: UINT) -> BOOL;
    fn TranslateMessage(lp_msg: *const MSG) -> BOOL;
    fn DispatchMessageW(lp_msg: *const MSG) -> LRESULT;
    fn PostMessageW(hwnd: HWND, msg: UINT, w_param: WPARAM, l_param: LPARAM) -> BOOL;
    fn PostQuitMessage(n_exit_code: i32);
    fn EnumWindows(
        lp_enum_func: unsafe extern "system" fn(HWND, LPARAM) -> BOOL,
        l_param: LPARAM,
    ) -> BOOL;
    fn GetClassNameW(hwnd: HWND, lp_class_name: *mut u16, n_max_count: i32) -> i32;
    fn GetWindowTextW(hwnd: HWND, lp_string: *mut u16, n_max_count: i32) -> i32;
    fn GetWindowThreadProcessId(hwnd: HWND, lpdw_process_id: *mut DWORD) -> DWORD;
    fn IsWindow(hwnd: HWND) -> BOOL;
    fn IsIconic(hwnd: HWND) -> BOOL;
    fn ShowWindow(hwnd: HWND, n_cmd_show: i32) -> BOOL;
    fn SetForegroundWindow(hwnd: HWND) -> BOOL;
    fn BringWindowToTop(hwnd: HWND) -> BOOL;
    fn GetForegroundWindow() -> HWND;
    fn AttachThreadInput(id_attach: DWORD, id_attach_to: DWORD, f_attach: BOOL) -> BOOL;
    fn CreatePopupMenu() -> HMENU;
    fn AppendMenuW(h_menu: HMENU, u_flags: UINT, u_id_new_item: usize, lp_new_item: *const u16) -> BOOL;
    fn TrackPopupMenu(
        h_menu: HMENU,
        u_flags: UINT,
        x: i32,
        y: i32,
        n_reserved: i32,
        hwnd: HWND,
        prc_rect: *const core::ffi::c_void,
    ) -> BOOL;
    fn DestroyMenu(h_menu: HMENU) -> BOOL;
    fn GetCursorPos(lp_point: *mut POINT) -> BOOL;
    fn LoadIconW(h_instance: HINSTANCE, lp_icon_name: *const u16) -> HICON;
    fn keybd_event(b_vk: u8, b_scan: u8, dw_flags: DWORD, dw_extra_info: usize);
}

#[link(name = "kernel32")]
extern "system" {
    fn FreeConsole() -> BOOL;
    fn GetModuleHandleW(lp_module_name: *const u16) -> HINSTANCE;
    fn GetCurrentThreadId() -> DWORD;
    fn OpenProcess(dw_desired_access: DWORD, b_inherit_handle: BOOL, dw_process_id: DWORD) -> HANDLE;
    fn TerminateProcess(h_process: HANDLE, u_exit_code: UINT) -> BOOL;
    fn CloseHandle(h_object: HANDLE) -> BOOL;
}

#[link(name = "shell32")]
extern "system" {
    fn Shell_NotifyIconW(dw_message: DWORD, lp_data: *mut NOTIFYICONDATAW) -> BOOL;
}

fn wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn copy_wide(dst: &mut [u16], s: &str) {
    dst.fill(0);
    for (i, ch) in OsStr::new(s).encode_wide().take(dst.len().saturating_sub(1)).enumerate() {
        dst[i] = ch;
    }
}

fn char_to_vk(c: char) -> Option<u32> {
    let up = c.to_ascii_uppercase();
    if ('A'..='Z').contains(&up) {
        Some(up as u32)
    } else {
        None
    }
}

fn key_down(vk: i32) -> bool {
    unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}

fn window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if n <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..n as usize])
}

fn window_title(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if n <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..n as usize])
}

fn is_mstsc_window(hwnd: HWND) -> bool {
    if hwnd == 0 || unsafe { IsWindow(hwnd) == 0 } {
        return false;
    }
    window_class(hwnd) == "TscShellContainerClass"
}

fn force_foreground(hwnd: HWND) {
    if hwnd == 0 || unsafe { IsWindow(hwnd) == 0 } {
        return;
    }
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }
        let fg = GetForegroundWindow();
        let cur_tid = GetCurrentThreadId();
        let fg_tid = if fg != 0 {
            GetWindowThreadProcessId(fg, ptr::null_mut())
        } else {
            0
        };
        let target_tid = GetWindowThreadProcessId(hwnd, ptr::null_mut());

        if fg_tid != 0 && fg_tid != cur_tid {
            AttachThreadInput(cur_tid, fg_tid, 1);
        }
        if target_tid != 0 && target_tid != cur_tid {
            AttachThreadInput(cur_tid, target_tid, 1);
        }

        // Standard Alt tap trick ensures SetForegroundWindow succeeds even across sessions
        keybd_event(VK_MENU as u8, 0, 0, 0);
        keybd_event(VK_MENU as u8, 0, KEYEVENTF_KEYUP, 0);
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);

        if target_tid != 0 && target_tid != cur_tid {
            AttachThreadInput(cur_tid, target_tid, 0);
        }
        if fg_tid != 0 && fg_tid != cur_tid {
            AttachThreadInput(cur_tid, fg_tid, 0);
        }
    }
}

struct EnumSearch {
    pid: u32,
    host_ip: String,
    found: HWND,
}

unsafe extern "system" fn enum_mstsc_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let search = &mut *(lparam as *mut EnumSearch);
    if window_class(hwnd) == "TscShellContainerClass" {
        let mut wpid: DWORD = 0;
        GetWindowThreadProcessId(hwnd, &mut wpid);
        if search.pid != 0 && wpid == search.pid {
            search.found = hwnd;
            return 0;
        }
        if !search.host_ip.is_empty() && window_title(hwnd).contains(&search.host_ip) {
            search.found = hwnd;
            return 0;
        }
    }
    1
}

fn find_mstsc_window(pid: u32, host_ip: &str) -> Option<HWND> {
    let mut search = EnumSearch {
        pid,
        host_ip: host_ip.to_string(),
        found: 0,
    };
    unsafe {
        EnumWindows(enum_mstsc_cb, &mut search as *mut EnumSearch as LPARAM);
    }
    if search.found != 0 {
        Some(search.found)
    } else {
        None
    }
}

// ============================================================================
// Network Quality Auto-Detection (netsh wlan + Tailscale + ping)
// ============================================================================

#[derive(Clone, Debug)]
struct NetProbe {
    chosen_profile: String, // "smooth" or "low"
    summary: String,
}

fn parse_first_f32(s: &str) -> Option<f32> {
    for tok in s.split(|c: char| !c.is_ascii_digit() && c != '.' && c != '-') {
        if let Ok(v) = tok.parse::<f32>() {
            return Some(v);
        }
    }
    None
}

fn run_hidden(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

fn detect_network_quality(host_ip: &str, mode_override: &str) -> NetProbe {
    let mut signal_pct: Option<i32> = None;
    let mut rx_mbps: Option<f32> = None;
    let mut tx_mbps: Option<f32> = None;
    let mut profile_name: Option<String> = None;
    let mut metered = false;
    let mut direct = false;
    let mut relayed = false;
    let mut rtt_avg_ms: Option<f32> = None;
    let mut loss_pct: f32 = 0.0;

    // 1. Wi-Fi signal % and link rates via netsh wlan (~30ms)
    if let Some(text) = run_hidden("netsh", &["wlan", "show", "interfaces"]) {
        for line in text.lines() {
            if let Some((k, v)) = line.split_once(':') {
                let kl = k.trim().to_ascii_lowercase();
                let vt = v.trim();
                if kl == "signal" || kl.contains("sinal") {
                    signal_pct = parse_first_f32(vt).map(|n| n as i32);
                } else if kl.contains("receive rate") || kl.contains("taxa de rece") {
                    rx_mbps = parse_first_f32(vt);
                } else if kl.contains("transmit rate") || kl.contains("taxa de trans") {
                    tx_mbps = parse_first_f32(vt);
                } else if kl == "profile" || kl == "perfil" {
                    profile_name = Some(vt.to_string());
                }
            }
        }
    }

    // Check metered cost for active Wi-Fi profile
    if let Some(ref pname) = profile_name {
        if let Some(text) = run_hidden("netsh", &["wlan", "show", "profiles", &format!("name={}", pname)]) {
            for line in text.lines() {
                if let Some((k, v)) = line.split_once(':') {
                    let kl = k.trim().to_ascii_lowercase();
                    let vl = v.trim().to_ascii_lowercase();
                    if (kl == "cost" || kl == "custo")
                        && (vl.contains("fixed") || vl.contains("variable") || vl.contains("fixo") || vl.contains("vari"))
                    {
                        metered = true;
                    }
                }
            }
        }
    }

    // 2. Tailscale direct vs relay
    if let Some(text) = run_hidden("tailscale", &["status"]) {
        for line in text.lines() {
            if line.contains(host_ip) {
                if line.contains("direct ") {
                    direct = true;
                } else if line.contains("relay ") {
                    relayed = true;
                }
                break;
            }
        }
    }

    // 3. Ping RTT & loss (3 pings, 1s timeout)
    if mode_override == "auto" {
        if let Some(text) = run_hidden("ping", &["-n", "3", "-w", "1000", host_ip]) {
            for line in text.lines() {
                if line.contains('%') && (line.contains('(') || line.to_ascii_lowercase().contains("loss")) {
                    if let Some(idx) = line.find('%') {
                        let prefix = &line[..idx];
                        let digits: String = prefix
                            .chars()
                            .rev()
                            .take_while(|c| c.is_ascii_digit())
                            .collect::<String>()
                            .chars()
                            .rev()
                            .collect();
                        if let Ok(v) = digits.parse::<f32>() {
                            loss_pct = v;
                        }
                    }
                }
                let lower = line.to_ascii_lowercase();
                if lower.contains("average") || lower.contains("dia =") || lower.contains("moyenne") {
                    if let Some(last_eq) = line.rsplit('=').next() {
                        rtt_avg_ms = parse_first_f32(last_eq);
                    }
                }
            }
        }
    }

    if mode_override == "smooth" {
        return NetProbe {
            chosen_profile: "smooth".to_string(),
            summary: "Manual override: Smooth (AVC 4:4:4)".to_string(),
        };
    }
    if mode_override == "low" {
        return NetProbe {
            chosen_profile: "low".to_string(),
            summary: "Manual override: Bad Wi-Fi (Ultra-Light)".to_string(),
        };
    }

    let mut slow_reasons = Vec::new();
    if relayed {
        slow_reasons.push("Tailscale relay".to_string());
    }
    if metered {
        slow_reasons.push("metered/hotspot".to_string());
    }
    if let Some(pct) = signal_pct {
        if pct < 55 {
            slow_reasons.push(format!("weak Wi-Fi {}%", pct));
        }
    }
    let min_rate = match (tx_mbps, rx_mbps) {
        (Some(tx), Some(rx)) => Some(tx.min(rx)),
        (Some(tx), None) => Some(tx),
        (None, Some(rx)) => Some(rx),
        (None, None) => None,
    };
    if let Some(rate) = min_rate {
        if rate < 80.0 {
            slow_reasons.push(format!("slow Wi-Fi {:.0} Mbps", rate));
        }
    }
    if loss_pct > 0.0 {
        slow_reasons.push(format!("{:.0}% packet loss", loss_pct));
    }
    if let Some(avg) = rtt_avg_ms {
        if avg > 45.0 {
            slow_reasons.push(format!("{:.0} ms RTT", avg));
        }
    }

    let chosen_profile = if slow_reasons.is_empty() {
        "smooth".to_string()
    } else {
        "low".to_string()
    };

    let mut details = Vec::new();
    if let Some(pct) = signal_pct {
        if let Some(rate) = tx_mbps.or(rx_mbps) {
            details.push(format!("Wi-Fi {}% ({:.0} Mbps)", pct, rate));
        } else {
            details.push(format!("Wi-Fi {}%", pct));
        }
    } else {
        details.push("Wired/LAN".to_string());
    }
    if let Some(avg) = rtt_avg_ms {
        let tag = if direct {
            "direct"
        } else if relayed {
            "relay"
        } else {
            "network"
        };
        details.push(format!("{:.0} ms {}", avg, tag));
    }
    let summary = if slow_reasons.is_empty() {
        details.join(" · ")
    } else {
        format!("{} ({})", details.join(" · "), slow_reasons.join(", "))
    };

    NetProbe {
        chosen_profile,
        summary,
    }
}

// ============================================================================
// RDP Profile Generator & Windows Session State
// ============================================================================

fn profiles_dir() -> PathBuf {
    let base = env::var("LOCALAPPDATA")
        .or_else(|_| env::var("TEMP"))
        .unwrap_or_else(|_| ".".to_string());
    PathBuf::from(base).join("WarpDesk").join("profiles")
}

fn write_rdp_profile(name: &str, cfg: &TargetCfg, is_low: bool) -> Result<PathBuf, String> {
    let dir = profiles_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("create_dir_all failed: {}", e))?;
    let suffix = if is_low { "low" } else { "smooth" };
    let path = dir.join(format!("{}-{}.rdp", name, suffix));

    let full_user = if cfg.rdp_domain.is_empty() {
        cfg.rdp_user.clone()
    } else {
        format!("{}\\{}", cfg.rdp_domain, cfg.rdp_user)
    };

    let profile = if is_low {
        format!(
            "full address:s:{ip}\r\n\
             username:s:{user}\r\n\
             screen mode id:i:2\r\n\
             use multimon:i:0\r\n\
             displayconnectionbar:i:0\r\n\
             smart sizing:i:0\r\n\
             dynamic resolution:i:1\r\n\
             keyboardhook:i:1\r\n\
             redirectclipboard:i:1\r\n\
             autoreconnection enabled:i:1\r\n\
             authentication level:i:0\r\n\
             prompt for credentials:i:0\r\n\
             negotiate security layer:i:1\r\n\
             connection type:i:2\r\n\
             networkautodetect:i:0\r\n\
             bandwidthautodetect:i:0\r\n\
             audiomode:i:2\r\n\
             disable wallpaper:i:1\r\n\
             disable full window drag:i:1\r\n\
             disable menu anims:i:1\r\n\
             disable themes:i:1\r\n\
             allow font smoothing:i:1\r\n\
             compression:i:1\r\n",
            ip = cfg.host_ip,
            user = full_user,
        )
    } else {
        format!(
            "full address:s:{ip}\r\n\
             username:s:{user}\r\n\
             screen mode id:i:2\r\n\
             use multimon:i:0\r\n\
             displayconnectionbar:i:0\r\n\
             smart sizing:i:0\r\n\
             dynamic resolution:i:1\r\n\
             keyboardhook:i:1\r\n\
             redirectclipboard:i:1\r\n\
             autoreconnection enabled:i:1\r\n\
             authentication level:i:0\r\n\
             prompt for credentials:i:0\r\n\
             negotiate security layer:i:1\r\n\
             connection type:i:7\r\n\
             networkautodetect:i:1\r\n\
             bandwidthautodetect:i:1\r\n\
             audiomode:i:0\r\n\
             disable wallpaper:i:0\r\n\
             allow font smoothing:i:1\r\n\
             allow desktop composition:i:1\r\n\
             compression:i:1\r\n",
            ip = cfg.host_ip,
            user = full_user,
        )
    };

    fs::write(&path, profile).map_err(|e| format!("write rdp profile failed: {}", e))?;
    Ok(path)
}

fn host_reachable(ip: &str, port: u16) -> bool {
    let Ok(addr) = format!("{}:{}", ip, port).parse::<SocketAddr>() else {
        return false;
    };
    TcpStream::connect_timeout(&addr, Duration::from_millis(700)).is_ok()
}

struct Session {
    pid: u32,
    hwnd: HWND,
    child: Option<Child>,
    active_profile: String,
}

struct WinState {
    config: AppConfig,
    sessions: HashMap<String, Session>,
    launching: HashSet<String>,
    last_local_hwnd: HWND,
    last_action: Instant,
    tray_hwnd: HWND,
    hook: HHOOK,
    pending_cmds: VecDeque<String>,
    pending_notifs: VecDeque<(String, String)>,
}

static GLOBAL: OnceLock<Arc<Mutex<WinState>>> = OnceLock::new();

fn global_state() -> &'static Arc<Mutex<WinState>> {
    GLOBAL.get_or_init(|| {
        Arc::new(Mutex::new(WinState {
            config: load_config(),
            sessions: HashMap::new(),
            launching: HashSet::new(),
            last_local_hwnd: 0,
            last_action: Instant::now() - Duration::from_secs(10),
            tray_hwnd: 0,
            hook: 0,
            pending_cmds: VecDeque::new(),
            pending_notifs: VecDeque::new(),
        }))
    })
}

fn post_notify(title: String, body: String) {
    let st = global_state();
    let hwnd = {
        let mut guard = st.lock().unwrap();
        guard.pending_notifs.push_back((title, body));
        guard.tray_hwnd
    };
    if hwnd != 0 {
        unsafe {
            PostMessageW(hwnd, WM_APP_NOTIFY, 0, 0);
        }
    }
}

fn schedule_rehook() {
    let hwnd = global_state().lock().unwrap().tray_hwnd;
    if hwnd == 0 {
        return;
    }
    thread::spawn(move || {
        for delay in [600u64, 2200u64] {
            thread::sleep(Duration::from_millis(delay));
            unsafe {
                PostMessageW(hwnd, WM_APP_REHOOK, 0, 0);
            }
        }
    });
}

impl WinState {
    fn reload_config(&mut self) {
        self.config = load_config();
    }

    fn default_target(&self) -> Option<String> {
        self.config.order.first().cloned()
    }

    fn reap_dead(&mut self) {
        let mut dead = Vec::new();
        for (name, sess) in self.sessions.iter_mut() {
            if let Some(child) = sess.child.as_mut() {
                if let Ok(Some(_)) = child.try_wait() {
                    dead.push(name.clone());
                    continue;
                }
            }
            if sess.hwnd != 0 && unsafe { IsWindow(sess.hwnd) == 0 } {
                sess.hwnd = 0;
            }
        }
        for name in dead {
            self.sessions.remove(&name);
        }
    }

    fn sync_session(&mut self, name: &str) -> Option<(u32, HWND)> {
        self.reap_dead();
        let cfg = self.config.targets.get(name)?.clone();
        if let Some(sess) = self.sessions.get_mut(name) {
            if sess.hwnd == 0 || unsafe { IsWindow(sess.hwnd) == 0 } {
                if let Some(h) = find_mstsc_window(sess.pid, &cfg.host_ip) {
                    sess.hwnd = h;
                }
            }
            return Some((sess.pid, sess.hwnd));
        }
        if let Some(h) = find_mstsc_window(0, &cfg.host_ip) {
            let mut pid: DWORD = 0;
            unsafe {
                GetWindowThreadProcessId(h, &mut pid);
            }
            self.sessions.insert(
                name.to_string(),
                Session {
                    pid,
                    hwnd: h,
                    child: None,
                    active_profile: "rdp".to_string(),
                },
            );
            return Some((pid, h));
        }
        None
    }
}

fn stop_target(st: &mut WinState, target: &str) -> bool {
    if let Some((pid, hwnd)) = st.sync_session(target) {
        if hwnd != 0 && unsafe { IsWindow(hwnd) != 0 } {
            unsafe {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
        }
        if pid != 0 {
            unsafe {
                let h = OpenProcess(0x0001, 0, pid);
                if h != 0 {
                    TerminateProcess(h, 0);
                    CloseHandle(h);
                }
            }
        }
        st.sessions.remove(target);
        true
    } else {
        false
    }
}

fn handle_command(raw_cmd: &str) -> String {
    let t0 = Instant::now();
    let parts: Vec<&str> = raw_cmd.trim().split_whitespace().collect();
    if parts.is_empty() {
        return "err empty\n".to_string();
    }

    let resolve = |arg: Option<&str>| -> Option<String> {
        if let Some(t) = arg {
            return Some(t.to_ascii_lowercase());
        }
        let mut st = global_state().lock().unwrap();
        st.reload_config();
        st.default_target()
    };

    match parts[0] {
        "focus" | "toggle" => {
            let Some(target) = resolve(parts.get(1).copied()) else {
                return "err no targets configured\n".to_string();
            };
            let mode_override = parts.get(2).copied();

            let (cfg, existing) = {
                let mut st = global_state().lock().unwrap();
                st.reload_config();
                let Some(cfg) = st.config.targets.get(&target).cloned() else {
                    return format!("err unknown target {}\n", target);
                };
                let fg = unsafe { GetForegroundWindow() };
                if fg != 0 && !is_mstsc_window(fg) {
                    st.last_local_hwnd = fg;
                }
                let existing = st.sync_session(&target);
                (cfg, existing)
            };

            if let Some((_pid, hwnd)) = existing {
                if hwnd != 0 {
                    force_foreground(hwnd);
                    schedule_rehook();
                    return format!(
                        "ok switch {} instant ({:.2}ms)\n",
                        target,
                        t0.elapsed().as_secs_f64() * 1000.0
                    );
                }
            }

            // Cold launch
            {
                let mut st = global_state().lock().unwrap();
                if !st.launching.insert(target.clone()) {
                    return format!("ok already_launching {}\n", target);
                }
            }

            let res = (|| -> String {
                if cfg.host_ip.is_empty() {
                    return format!("err target {} has no host_ip\n", target);
                }
                if !host_reachable(&cfg.host_ip, 3389) {
                    post_notify(
                        format!("{} Unreachable", cfg.host_name),
                        format!("Could not reach {}:3389 over Tailscale/LAN.", cfg.host_ip),
                    );
                    return format!("err unreachable {}\n", cfg.host_ip);
                }

                let eff_mode = mode_override.unwrap_or(&cfg.rdp_mode);
                let probe = detect_network_quality(&cfg.host_ip, eff_mode);
                let is_low = probe.chosen_profile == "low";
                let rdp_path = match write_rdp_profile(&target, &cfg, is_low) {
                    Ok(p) => p,
                    Err(e) => return format!("err {}\n", e),
                };

                let child = match Command::new("mstsc.exe")
                    .arg(&rdp_path)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                {
                    Ok(c) => c,
                    Err(e) => return format!("err failed to launch mstsc.exe: {}\n", e),
                };
                let pid = child.id();

                let notif_title = if is_low {
                    format!("{} · Bad Wi-Fi (Ultra-Light)", cfg.host_name)
                } else {
                    format!("{} · Smooth (AVC 4:4:4)", cfg.host_name)
                };
                post_notify(notif_title, probe.summary.clone());

                {
                    let mut st = global_state().lock().unwrap();
                    st.sessions.insert(
                        target.clone(),
                        Session {
                            pid,
                            hwnd: 0,
                            child: Some(child),
                            active_profile: probe.chosen_profile.clone(),
                        },
                    );
                }

                // Re-install LL keyboard hook AFTER mstsc.exe hooks so our escape shortcut stays on top!
                schedule_rehook();

                format!(
                    "ok launch_rdp {} profile={} pid={} ({})\n",
                    target, probe.chosen_profile, pid, probe.summary
                )
            })();

            global_state().lock().unwrap().launching.remove(&target);
            res
        }
        "local" => {
            let fg = unsafe { GetForegroundWindow() };
            let last_local = {
                let mut st = global_state().lock().unwrap();
                let mut minimized_any = false;
                if is_mstsc_window(fg) {
                    unsafe {
                        ShowWindow(fg, SW_MINIMIZE);
                    }
                    minimized_any = true;
                }
                if !minimized_any {
                    for sess in st.sessions.values_mut() {
                        if sess.hwnd != 0 && unsafe { IsWindow(sess.hwnd) != 0 && IsIconic(sess.hwnd) == 0 } {
                            unsafe {
                                ShowWindow(sess.hwnd, SW_MINIMIZE);
                            }
                        }
                    }
                }
                st.last_local_hwnd
            };
            if last_local != 0 && unsafe { IsWindow(last_local) != 0 } {
                force_foreground(last_local);
            }
            format!("ok local ({:.2}ms)\n", t0.elapsed().as_secs_f64() * 1000.0)
        }
        "reconnect" => {
            let Some(target) = resolve(parts.get(1).copied()) else {
                return "err no targets configured\n".to_string();
            };
            let mode_arg = parts.get(2).copied();
            if let Some(m) = mode_arg {
                if matches!(m, "auto" | "smooth" | "low") {
                    set_config_key(&target, "rdp_mode", m);
                }
            }
            {
                let mut st = global_state().lock().unwrap();
                stop_target(&mut st, &target);
            }
            thread::sleep(Duration::from_millis(350));
            let cmd = match mode_arg {
                Some(m) => format!("focus {} {}", target, m),
                None => format!("focus {}", target),
            };
            handle_command(&cmd)
        }
        "mode" => {
            let Some(target) = resolve(parts.get(1).copied()) else {
                return "err no targets configured\n".to_string();
            };
            let arg = parts.get(2).copied().unwrap_or("status");
            let mut st = global_state().lock().unwrap();
            st.reload_config();
            match arg {
                "auto" | "smooth" | "low" => {
                    set_config_key(&target, "rdp_mode", arg);
                    st.reload_config();
                    format!("ok mode {}={}\n", target, arg)
                }
                _ => {
                    let cur = st
                        .config
                        .targets
                        .get(&target)
                        .map(|c| c.rdp_mode.as_str())
                        .unwrap_or("unknown");
                    format!("ok mode {}={}\n", target, cur)
                }
            }
        }
        "netcheck" => {
            let Some(target) = resolve(parts.get(1).copied()) else {
                return "err no targets configured\n".to_string();
            };
            let cfg = {
                let mut st = global_state().lock().unwrap();
                st.reload_config();
                st.config.targets.get(&target).cloned()
            };
            let Some(cfg) = cfg else {
                return format!("err unknown target {}\n", target);
            };
            let probe = detect_network_quality(&cfg.host_ip, "auto");
            format!(
                "ok {} recommended={} mode_cfg={} | {}\n",
                target, probe.chosen_profile, cfg.rdp_mode, probe.summary
            )
        }
        "clear-password" => {
            let Some(target) = resolve(parts.get(1).copied()) else {
                return "err no targets configured\n".to_string();
            };
            let host_ip = {
                let st = global_state().lock().unwrap();
                st.config
                    .targets
                    .get(&target)
                    .map(|c| c.host_ip.clone())
                    .unwrap_or_default()
            };
            if !host_ip.is_empty() {
                let _ = run_hidden("cmdkey", &[&format!("/delete:TERMSRV/{}", host_ip)]);
            }
            post_notify(
                format!("{} Credentials Cleared", target),
                "Next RDP launch will prompt for your Windows password.".to_string(),
            );
            format!("ok cleared_password {}\n", target)
        }
        "stop" => {
            let arg = parts.get(1).copied().unwrap_or("all");
            let mut st = global_state().lock().unwrap();
            st.reload_config();
            let list: Vec<String> = if arg == "all" {
                st.config.order.clone()
            } else {
                vec![arg.to_ascii_lowercase()]
            };
            let mut stopped = Vec::new();
            for t in list {
                if stop_target(&mut st, &t) {
                    stopped.push(t);
                }
            }
            format!("ok stopped={}\n", stopped.join(","))
        }
        "status" => {
            let mut st = global_state().lock().unwrap();
            st.reload_config();
            let order = st.config.order.clone();
            let mut items = Vec::new();
            for name in order {
                let live = st.sync_session(&name).is_some();
                if live {
                    let prof = st
                        .sessions
                        .get(&name)
                        .map(|s| s.active_profile.as_str())
                        .unwrap_or("live");
                    items.push(format!("{}=live({})", name, prof));
                } else {
                    items.push(format!("{}=off", name));
                }
            }
            format!("ok {}\n", items.join(" "))
        }
        _ => format!("err unknown command {}\n", parts[0]),
    }
}

// ============================================================================
// Low-Level Keyboard Hook (stays above mstsc.exe to escape fullscreen grabs!)
// ============================================================================

unsafe extern "system" fn ll_keyboard_proc(n_code: i32, w_param: WPARAM, l_param: LPARAM) -> LRESULT {
    if n_code >= 0 && (w_param as u32 == WM_KEYDOWN || w_param as u32 == WM_SYSKEYDOWN) {
        let kb = &*(l_param as *const KBDLLHOOKSTRUCT);
        let vk = kb.vk_code;
        let win = key_down(VK_LWIN) || key_down(VK_RWIN);
        let shift = key_down(VK_SHIFT);
        let ctrl = key_down(VK_CONTROL);
        let alt = key_down(VK_MENU);

        let cmd: Option<String> = if vk == VK_Q && ctrl && alt && shift && !win {
            Some("local".to_string())
        } else if win && shift && !ctrl && !alt {
            if vk == VK_L {
                Some("local".to_string())
            } else if let Ok(st) = global_state().try_lock() {
                st.config.targets.iter().find_map(|(name, cfg)| {
                    cfg.hotkey
                        .and_then(char_to_vk)
                        .filter(|&k| k == vk)
                        .map(|_| format!("focus {}", name))
                })
            } else {
                None
            }
        } else {
            None
        };

        if let Some(cmd) = cmd {
            if let Ok(mut st) = global_state().try_lock() {
                if st.last_action.elapsed() > Duration::from_millis(180) {
                    st.last_action = Instant::now();
                    let hwnd = st.tray_hwnd;
                    st.pending_cmds.push_back(cmd);
                    drop(st);
                    if hwnd != 0 {
                        PostMessageW(hwnd, WM_APP_CMD, 0, 0);
                    }
                    // Swallow hotkey so neither local nor remote Windows triggers unintended actions
                    return 1;
                }
            }
        }
    }
    CallNextHookEx(0, n_code, w_param, l_param)
}

fn install_or_reinstall_hook() {
    let mut st = global_state().lock().unwrap();
    unsafe {
        if st.hook != 0 {
            UnhookWindowsHookEx(st.hook);
            st.hook = 0;
        }
        let hmod = GetModuleHandleW(ptr::null());
        st.hook = SetWindowsHookExW(WH_KEYBOARD_LL, ll_keyboard_proc, hmod, 0);
    }
}

fn show_tray_menu(hwnd: HWND) {
    let (order, targets) = {
        let mut st = global_state().lock().unwrap();
        st.reload_config();
        (st.config.order.clone(), st.config.targets.clone())
    };
    unsafe {
        let menu = CreatePopupMenu();
        for (idx, name) in order.iter().enumerate() {
            if let Some(cfg) = targets.get(name) {
                let hk = cfg
                    .hotkey
                    .map(|c| format!("  (Win+Shift+{})", c.to_ascii_uppercase()))
                    .unwrap_or_default();
                let label = wide_null(&format!("{} · RDP{}", cfg.host_name, hk));
                AppendMenuW(menu, MF_STRING, CMD_FOCUS_BASE + idx, label.as_ptr());
            }
        }
        let back_lbl = wide_null("Back to Local Desktop  (Ctrl+Alt+Shift+Q)");
        AppendMenuW(menu, MF_STRING, CMD_LOCAL, back_lbl.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());

        for (id, text) in [
            (CMD_MODE_AUTO, "Quality: Auto (Wi-Fi + Latency)"),
            (CMD_MODE_SMOOTH, "Quality: Smooth (AVC 4:4:4)"),
            (CMD_MODE_LOW, "Quality: Bad Wi-Fi (Ultra-Light)"),
            (CMD_NETCHECK, "Check Wi-Fi / Latency Now"),
        ] {
            let w = wide_null(text);
            AppendMenuW(menu, MF_STRING, id, w.as_ptr());
        }

        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        for (id, text) in [
            (CMD_STOP_ALL, "Disconnect All"),
            (CMD_CLEAR_PW, "Clear Saved RDP Credentials"),
            (CMD_QUIT, "Quit WarpDesk"),
        ] {
            let w = wide_null(text);
            AppendMenuW(menu, MF_STRING, id, w.as_ptr());
        }

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        TrackPopupMenu(menu, TPM_BOTTOMALIGN | TPM_LEFTALIGN, pt.x, pt.y, 0, hwnd, ptr::null());
        DestroyMenu(menu);
    }
}

fn show_balloon(hwnd: HWND, title: &str, body: &str) {
    let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    nid.cb_size = std::mem::size_of::<NOTIFYICONDATAW>() as DWORD;
    nid.hwnd = hwnd;
    nid.u_id = 1;
    nid.u_flags = NIF_INFO;
    nid.dw_info_flags = NIIF_INFO;
    copy_wide(&mut nid.sz_info_title, title);
    copy_wide(&mut nid.sz_info, body);
    unsafe {
        Shell_NotifyIconW(NIM_MODIFY, &mut nid);
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: UINT, w_param: WPARAM, l_param: LPARAM) -> LRESULT {
    match msg {
        WM_APP_TRAY => {
            let ev = (l_param & 0xFFFF) as u32;
            if ev == WM_RBUTTONUP {
                show_tray_menu(hwnd);
            } else if ev == WM_LBUTTONDBLCLK {
                thread::spawn(|| {
                    let _ = handle_command("focus");
                });
            }
            0
        }
        WM_APP_CMD => {
            let cmd = global_state().lock().unwrap().pending_cmds.pop_front();
            if let Some(c) = cmd {
                thread::spawn(move || {
                    let _ = handle_command(&c);
                });
            }
            0
        }
        WM_APP_REHOOK => {
            install_or_reinstall_hook();
            0
        }
        WM_APP_NOTIFY => {
            let notif = global_state().lock().unwrap().pending_notifs.pop_front();
            if let Some((title, body)) = notif {
                show_balloon(hwnd, &title, &body);
            }
            0
        }
        WM_COMMAND => {
            let id = w_param & 0xFFFF;
            if id >= CMD_FOCUS_BASE && id < CMD_FOCUS_BASE + 100 {
                let idx = id - CMD_FOCUS_BASE;
                let target = global_state().lock().unwrap().config.order.get(idx).cloned();
                if let Some(t) = target {
                    thread::spawn(move || {
                        let _ = handle_command(&format!("focus {}", t));
                    });
                }
            } else {
                match id {
                    CMD_LOCAL => {
                        thread::spawn(|| {
                            let _ = handle_command("local");
                        });
                    }
                    CMD_MODE_AUTO => {
                        thread::spawn(|| {
                            let _ = handle_command("reconnect");
                        });
                    }
                    CMD_MODE_SMOOTH => {
                        thread::spawn(|| {
                            let t = global_state().lock().unwrap().default_target().unwrap_or_default();
                            if !t.is_empty() {
                                let _ = handle_command(&format!("reconnect {} smooth", t));
                            }
                        });
                    }
                    CMD_MODE_LOW => {
                        thread::spawn(|| {
                            let t = global_state().lock().unwrap().default_target().unwrap_or_default();
                            if !t.is_empty() {
                                let _ = handle_command(&format!("reconnect {} low", t));
                            }
                        });
                    }
                    CMD_NETCHECK => {
                        thread::spawn(|| {
                            let res = handle_command("netcheck");
                            post_notify(
                                "WarpDesk Network Check".to_string(),
                                res.trim().trim_start_matches("ok ").to_string(),
                            );
                        });
                    }
                    CMD_STOP_ALL => {
                        thread::spawn(|| {
                            let _ = handle_command("stop all");
                        });
                    }
                    CMD_CLEAR_PW => {
                        thread::spawn(|| {
                            let _ = handle_command("clear-password");
                        });
                    }
                    CMD_QUIT => {
                        PostQuitMessage(0);
                    }
                    _ => {}
                }
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, w_param, l_param),
    }
}

fn spawn_ipc_server() {
    thread::spawn(|| {
        let Ok(listener) = TcpListener::bind(IPC_ADDR) else {
            return;
        };
        for stream in listener.incoming().flatten() {
            thread::spawn(move || {
                let mut stream = stream;
                let mut line = String::new();
                let mut reader = BufReader::new(&stream);
                if reader.read_line(&mut line).is_ok() {
                    let reply = handle_command(line.trim());
                    let _ = stream.write_all(reply.as_bytes());
                }
            });
        }
    });
}

fn run_daemon() {
    // Detach console so daemon + tray runs silently in background with zero terminal window
    unsafe {
        FreeConsole();
    }

    spawn_ipc_server();

    let hinst = unsafe { GetModuleHandleW(ptr::null()) };
    let class_name = wide_null("WarpDeskHiddenWindow");
    let wc = WNDCLASSW {
        style: 0,
        lpfn_wnd_proc: Some(wnd_proc),
        cb_cls_extra: 0,
        cb_wnd_extra: 0,
        h_instance: hinst,
        h_icon: 0,
        h_cursor: 0,
        hbr_background: 0,
        lpsz_menu_name: ptr::null(),
        lpsz_class_name: class_name.as_ptr(),
    };
    unsafe {
        RegisterClassW(&wc);
    }

    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            wide_null("WarpDesk").as_ptr(),
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            hinst,
            ptr::null(),
        )
    };
    if hwnd == 0 {
        return;
    }

    global_state().lock().unwrap().tray_hwnd = hwnd;

    // Add native Windows system tray icon
    let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    nid.cb_size = std::mem::size_of::<NOTIFYICONDATAW>() as DWORD;
    nid.hwnd = hwnd;
    nid.u_id = 1;
    nid.u_flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.u_callback_message = WM_APP_TRAY;
    nid.h_icon = unsafe { LoadIconW(0, IDI_APPLICATION as *const u16) };
    copy_wide(
        &mut nid.sz_tip,
        "WarpDesk · Win+Shift+H (Remote) · Ctrl+Alt+Shift+Q (Back)",
    );
    unsafe {
        Shell_NotifyIconW(NIM_ADD, &mut nid);
    }

    install_or_reinstall_hook();

    let mut msg: MSG = unsafe { std::mem::zeroed() };
    unsafe {
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Shell_NotifyIconW(NIM_DELETE, &mut nid);
        let hook = global_state().lock().unwrap().hook;
        if hook != 0 {
            UnhookWindowsHookEx(hook);
        }
    }
}

fn send_to_daemon(cmd: &str) -> Option<String> {
    let mut stream = TcpStream::connect(IPC_ADDR).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    stream.write_all(format!("{}\n", cmd).as_bytes()).ok()?;
    let mut resp = String::new();
    let mut reader = BufReader::new(stream);
    reader.read_line(&mut resp).ok()?;
    Some(resp)
}

pub fn run() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!(
            "Usage: warpdesk <daemon|focus [target] [auto|smooth|low]|local|reconnect [target] [auto|smooth|low]|mode [target] [auto|smooth|low|status]|netcheck [target]|clear-password [target]|stop [target|all]|status>"
        );
        std::process::exit(2);
    }

    if args[0] == "daemon" {
        run_daemon();
        return;
    }

    let cmd = args.join(" ");
    if let Some(resp) = send_to_daemon(&cmd) {
        print!("{}", resp);
        return;
    }

    let resp = handle_command(&cmd);
    print!("{}", resp);
}
