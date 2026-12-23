use std::collections::{HashMap, HashSet};
use std::env;
use std::ffi::CString;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::os::raw::{c_char, c_int, c_long, c_uchar, c_ulong, c_void};
use std::os::unix::io::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

// ============================================================================
// Raw Linux / POSIX / X11 FFI (zero external crates, <10ms switch latency)
// ============================================================================

#[repr(C)]
#[derive(Clone, Copy)]
struct InputEvent {
    tv_sec: i64,
    tv_usec: i64,
    type_: u16,
    code: u16,
    value: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PollFd {
    fd: c_int,
    events: i16,
    revents: i16,
}

const POLLIN: i16 = 0x0001;
const EV_KEY: u16 = 0x01;
const KEY_LEFTSHIFT: u16 = 42;
const KEY_RIGHTSHIFT: u16 = 54;
const KEY_LEFTCTRL: u16 = 29;
const KEY_RIGHTCTRL: u16 = 97;
const KEY_LEFTALT: u16 = 56;
const KEY_RIGHTALT: u16 = 100;
const KEY_LEFTMETA: u16 = 125;
const KEY_RIGHTMETA: u16 = 126;
const KEY_Q: u16 = 16;
const KEY_L: u16 = 38;
const KEY_H: u16 = 35;
const KEY_MAX: usize = 0x2ff;

fn char_to_evdev_key(c: char) -> Option<u16> {
    match c.to_ascii_lowercase() {
        'q' => Some(16),
        'w' => Some(17),
        'e' => Some(18),
        'r' => Some(19),
        't' => Some(20),
        'y' => Some(21),
        'u' => Some(22),
        'i' => Some(23),
        'o' => Some(24),
        'p' => Some(25),
        'a' => Some(30),
        's' => Some(31),
        'd' => Some(32),
        'f' => Some(33),
        'g' => Some(34),
        'h' => Some(35),
        'j' => Some(36),
        'k' => Some(37),
        'l' => Some(38),
        'z' => Some(44),
        'x' => Some(45),
        'c' => Some(46),
        'v' => Some(47),
        'b' => Some(48),
        'n' => Some(49),
        'm' => Some(50),
        _ => None,
    }
}

const fn eviocgbit(ev: u32, len: usize) -> c_ulong {
    let dir: c_ulong = 2; // _IOC_READ
    let ty: c_ulong = b'E' as c_ulong;
    let nr: c_ulong = (0x20 + ev) as c_ulong;
    let size: c_ulong = len as c_ulong;
    (dir << 30) | (size << 16) | (ty << 8) | nr
}

const O_NONBLOCK: c_int = 0x800;
const F_GETFL: c_int = 3;
const F_SETFL: c_int = 4;
const SIGTERM: c_int = 15;
const WNOHANG: c_int = 1;

extern "C" {
    fn poll(fds: *mut PollFd, nfds: c_ulong, timeout: c_int) -> c_int;
    fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
    fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
    fn kill(pid: c_int, sig: c_int) -> c_int;
    fn waitpid(pid: c_int, status: *mut c_int, options: c_int) -> c_int;
}

// X11 FFI
enum XDisplay {}
type Window = c_ulong;
type Atom = c_ulong;

const SUBSTRUCTURE_NOTIFY_MASK: c_long = 1 << 19;
const SUBSTRUCTURE_REDIRECT_MASK: c_long = 1 << 20;
const CLIENT_MESSAGE: c_int = 33;
const ANY_PROPERTY_TYPE: Atom = 0;

#[repr(C)]
#[derive(Clone, Copy)]
struct XClientMessageEvent {
    type_: c_int,
    serial: c_ulong,
    send_event: c_int,
    display: *mut XDisplay,
    window: Window,
    message_type: Atom,
    format: c_int,
    data: [c_long; 5],
}

#[repr(C)]
union XEvent {
    type_: c_int,
    xclient: XClientMessageEvent,
    pad: [c_long; 24],
}

#[link(name = "X11")]
extern "C" {
    fn XOpenDisplay(display_name: *const c_char) -> *mut XDisplay;
    fn XCloseDisplay(display_name: *mut XDisplay) -> c_int;
    fn XDefaultRootWindow(display: *mut XDisplay) -> Window;
    fn XDefaultScreen(display: *mut XDisplay) -> c_int;
    fn XInternAtom(display: *mut XDisplay, atom_name: *const c_char, only_if_exists: c_int) -> Atom;
    fn XGetWindowProperty(
        display: *mut XDisplay,
        w: Window,
        property: Atom,
        long_offset: c_long,
        long_length: c_long,
        delete: c_int,
        req_type: Atom,
        actual_type_return: *mut Atom,
        actual_format_return: *mut c_int,
        nitems_return: *mut c_ulong,
        bytes_after_return: *mut c_ulong,
        prop_return: *mut *mut c_uchar,
    ) -> c_int;
    fn XFree(data: *mut c_void) -> c_int;
    fn XSendEvent(
        display: *mut XDisplay,
        w: Window,
        propagate: c_int,
        event_mask: c_long,
        event_send: *mut XEvent,
    ) -> c_int;
    fn XRaiseWindow(display: *mut XDisplay, w: Window) -> c_int;
    fn XIconifyWindow(display: *mut XDisplay, w: Window, screen: c_int) -> c_int;
    fn XMapRaised(display: *mut XDisplay, w: Window) -> c_int;
    fn XFlush(display: *mut XDisplay) -> c_int;
    fn XSync(display: *mut XDisplay, discard: c_int) -> c_int;
    fn XSetErrorHandler(
        handler: Option<extern "C" fn(*mut XDisplay, *mut c_void) -> c_int>,
    ) -> *mut c_void;
}

extern "C" fn ignore_x11_error(_dpy: *mut XDisplay, _ev: *mut c_void) -> c_int {
    0
}

struct X11 {
    dpy: *mut XDisplay,
    root: Window,
    screen: c_int,
    net_current_desktop: Atom,
    net_number_of_desktops: Atom,
    net_client_list: Atom,
    net_active_window: Atom,
    net_close_window: Atom,
    net_wm_pid: Atom,
    net_wm_desktop: Atom,
    net_wm_state: Atom,
    net_wm_state_fullscreen: Atom,
    net_wm_name: Atom,
    wm_class: Atom,
}

unsafe impl Send for X11 {}

impl X11 {
    fn open() -> Result<Self, String> {
        unsafe {
            XSetErrorHandler(Some(ignore_x11_error));
            let display_env = env::var("DISPLAY").unwrap_or_else(|_| ":0".to_string());
            let c_disp = CString::new(display_env).unwrap();
            let dpy = XOpenDisplay(c_disp.as_ptr());
            if dpy.is_null() {
                return Err("Failed to open X11 display".to_string());
            }
            let root = XDefaultRootWindow(dpy);
            let screen = XDefaultScreen(dpy);
            let atom = |name: &str| {
                let c = CString::new(name).unwrap();
                XInternAtom(dpy, c.as_ptr(), 0)
            };
            Ok(Self {
                dpy,
                root,
                screen,
                net_current_desktop: atom("_NET_CURRENT_DESKTOP"),
                net_number_of_desktops: atom("_NET_NUMBER_OF_DESKTOPS"),
                net_client_list: atom("_NET_CLIENT_LIST"),
                net_active_window: atom("_NET_ACTIVE_WINDOW"),
                net_close_window: atom("_NET_CLOSE_WINDOW"),
                net_wm_pid: atom("_NET_WM_PID"),
                net_wm_desktop: atom("_NET_WM_DESKTOP"),
                net_wm_state: atom("_NET_WM_STATE"),
                net_wm_state_fullscreen: atom("_NET_WM_STATE_FULLSCREEN"),
                net_wm_name: atom("_NET_WM_NAME"),
                wm_class: atom("WM_CLASS"),
            })
        }
    }

    fn get_u32_prop(&self, win: Window, prop: Atom) -> Option<u32> {
        unsafe {
            let mut actual_type: Atom = 0;
            let mut actual_format: c_int = 0;
            let mut nitems: c_ulong = 0;
            let mut bytes_after: c_ulong = 0;
            let mut data: *mut c_uchar = std::ptr::null_mut();
            let status = XGetWindowProperty(
                self.dpy,
                win,
                prop,
                0,
                1,
                0,
                ANY_PROPERTY_TYPE,
                &mut actual_type,
                &mut actual_format,
                &mut nitems,
                &mut bytes_after,
                &mut data,
            );
            if status != 0 || data.is_null() || nitems == 0 {
                if !data.is_null() {
                    XFree(data as *mut c_void);
                }
                return None;
            }
            let val = *(data as *const c_ulong) as u32;
            XFree(data as *mut c_void);
            Some(val)
        }
    }

    fn get_window_list_prop(&self, win: Window, prop: Atom) -> Vec<Window> {
        unsafe {
            let mut actual_type: Atom = 0;
            let mut actual_format: c_int = 0;
            let mut nitems: c_ulong = 0;
            let mut bytes_after: c_ulong = 0;
            let mut data: *mut c_uchar = std::ptr::null_mut();
            let status = XGetWindowProperty(
                self.dpy,
                win,
                prop,
                0,
                4096,
                0,
                ANY_PROPERTY_TYPE,
                &mut actual_type,
                &mut actual_format,
                &mut nitems,
                &mut bytes_after,
                &mut data,
            );
            if status != 0 || data.is_null() || nitems == 0 {
                if !data.is_null() {
                    XFree(data as *mut c_void);
                }
                return Vec::new();
            }
            let slice = std::slice::from_raw_parts(data as *const Window, nitems as usize);
            let res = slice.to_vec();
            XFree(data as *mut c_void);
            res
        }
    }

    fn get_string_prop(&self, win: Window, prop: Atom) -> Option<String> {
        unsafe {
            let mut actual_type: Atom = 0;
            let mut actual_format: c_int = 0;
            let mut nitems: c_ulong = 0;
            let mut bytes_after: c_ulong = 0;
            let mut data: *mut c_uchar = std::ptr::null_mut();
            let status = XGetWindowProperty(
                self.dpy,
                win,
                prop,
                0,
                1024,
                0,
                ANY_PROPERTY_TYPE,
                &mut actual_type,
                &mut actual_format,
                &mut nitems,
                &mut bytes_after,
                &mut data,
            );
            if status != 0 || data.is_null() || nitems == 0 {
                if !data.is_null() {
                    XFree(data as *mut c_void);
                }
                return None;
            }
            let bytes = std::slice::from_raw_parts(data, nitems as usize);
            let s = String::from_utf8_lossy(bytes).replace('\0', " ");
            XFree(data as *mut c_void);
            Some(s)
        }
    }

    fn send_client_msg(&self, target_win: Window, msg_type: Atom, data: [c_long; 5]) {
        unsafe {
            let mut ev = XEvent {
                xclient: XClientMessageEvent {
                    type_: CLIENT_MESSAGE,
                    serial: 0,
                    send_event: 1,
                    display: self.dpy,
                    window: target_win,
                    message_type: msg_type,
                    format: 32,
                    data,
                },
            };
            XSendEvent(
                self.dpy,
                self.root,
                0,
                SUBSTRUCTURE_REDIRECT_MASK | SUBSTRUCTURE_NOTIFY_MASK,
                &mut ev,
            );
            XFlush(self.dpy);
        }
    }

    fn current_desktop(&self) -> u32 {
        self.get_u32_prop(self.root, self.net_current_desktop)
            .unwrap_or(0)
    }

    fn ensure_desktops(&self, min_count: u32) {
        let count = self
            .get_u32_prop(self.root, self.net_number_of_desktops)
            .unwrap_or(1);
        if count < min_count {
            self.send_client_msg(
                self.root,
                self.net_number_of_desktops,
                [min_count as c_long, 0, 0, 0, 0],
            );
            unsafe {
                XSync(self.dpy, 0);
            }
        }
    }

    fn switch_desktop(&self, desktop: u32) {
        self.send_client_msg(
            self.root,
            self.net_current_desktop,
            [desktop as c_long, 0, 0, 0, 0],
        );
        unsafe {
            XSync(self.dpy, 0);
        }
    }

    /// Switch away cleanly even if the active fullscreen remote window holds an X11 grab.
    fn switch_desktop_reliable(&self, desktop: u32, leaving_win: Option<Window>) {
        self.switch_desktop(desktop);
        for _ in 0..4 {
            if self.current_desktop() == desktop {
                return;
            }
            thread::sleep(Duration::from_millis(5));
        }
        if let Some(w) = leaving_win {
            unsafe {
                XIconifyWindow(self.dpy, w, self.screen);
                XSync(self.dpy, 0);
            }
            thread::sleep(Duration::from_millis(12));
            self.switch_desktop(desktop);
        }
    }

    fn active_window(&self) -> Option<Window> {
        let wins = self.get_window_list_prop(self.root, self.net_active_window);
        wins.first().copied().filter(|&w| w != 0)
    }

    fn client_list(&self) -> Vec<Window> {
        self.get_window_list_prop(self.root, self.net_client_list)
    }

    fn window_pid(&self, win: Window) -> Option<u32> {
        self.get_u32_prop(win, self.net_wm_pid)
    }

    fn window_desktop(&self, win: Window) -> Option<u32> {
        self.get_u32_prop(win, self.net_wm_desktop)
    }

    fn window_class_lower(&self, win: Window) -> String {
        self.get_string_prop(win, self.wm_class)
            .unwrap_or_default()
            .to_ascii_lowercase()
    }

    fn is_remote_window(&self, win: Window) -> bool {
        let cls = self.window_class_lower(win);
        if cls.contains("moonlight")
            || cls.contains("xfreerdp")
            || cls.contains("freerdp")
            || cls.contains("warpdesk-")
        {
            return true;
        }
        if let Some(pid) = self.window_pid(win) {
            if let Ok(cmdline) = fs::read_to_string(format!("/proc/{}/cmdline", pid)) {
                if cmdline.contains("moonlight") || cmdline.contains("xfreerdp") {
                    return true;
                }
            }
        }
        false
    }

    fn is_sticky_or_desktop(&self, win: Window) -> bool {
        match self.window_desktop(win) {
            None => true,
            Some(0xFFFF_FFFF) => true,
            Some(_) => false,
        }
    }

    fn is_remote_ws_intruder(&self, win: Window, remote_workspaces: &[u32]) -> bool {
        if self.is_sticky_or_desktop(win) || self.is_remote_window(win) {
            return false;
        }
        if let Some(ws) = self.window_desktop(win) {
            return remote_workspaces.contains(&ws);
        }
        false
    }

    fn find_windows_by_pid(&self, pid: u32) -> Vec<Window> {
        self.client_list()
            .into_iter()
            .filter(|&w| self.window_pid(w) == Some(pid))
            .collect()
    }

    fn find_windows_by_wm_class(&self, needle: &str) -> Vec<Window> {
        let needle_lower = needle.to_ascii_lowercase();
        self.client_list()
            .into_iter()
            .filter(|&w| self.window_class_lower(w).contains(&needle_lower))
            .collect()
    }

    fn window_name(&self, win: Window) -> String {
        self.get_string_prop(win, self.net_wm_name)
            .unwrap_or_default()
    }

    fn find_window_by_pid(&self, pid: u32) -> Option<Window> {
        let wins = self.find_windows_by_pid(pid);
        if let Some(&stream_win) = wins
            .iter()
            .find(|&&w| self.window_name(w).contains(" - Moonlight"))
        {
            return Some(stream_win);
        }
        wins.into_iter().next()
    }

    fn find_moonlight_window_by_target(
        &self,
        host_ip: &str,
        host_name: &str,
        app: &str,
    ) -> Option<(u32, Window)> {
        for w in self.client_list() {
            if let Some(pid) = self.window_pid(w) {
                if let Ok(raw) = fs::read(format!("/proc/{}/cmdline", pid)) {
                    let cmd = String::from_utf8_lossy(&raw);
                    if cmd.contains("moonlight")
                        && (cmd.contains(host_ip) || cmd.contains(host_name))
                        && cmd.contains(app)
                    {
                        return Some((pid, w));
                    }
                }
            }
        }
        None
    }

    fn move_window_to_desktop(&self, win: Window, desktop: u32) {
        self.send_client_msg(win, self.net_wm_desktop, [desktop as c_long, 2, 0, 0, 0]);
        unsafe {
            XFlush(self.dpy);
        }
    }

    fn activate_window(&self, win: Window) {
        unsafe {
            XMapRaised(self.dpy, win);
            XRaiseWindow(self.dpy, win);
        }
        self.send_client_msg(win, self.net_active_window, [2, 0, 0, 0, 0]);
        unsafe {
            XSync(self.dpy, 0);
        }
    }

    fn set_fullscreen(&self, win: Window) {
        self.send_client_msg(
            win,
            self.net_wm_state,
            [1, self.net_wm_state_fullscreen as c_long, 0, 2, 0],
        );
    }

    fn close_window(&self, win: Window) {
        self.send_client_msg(win, self.net_close_window, [0, 2, 0, 0, 0]);
    }
}

impl Drop for X11 {
    fn drop(&mut self) {
        unsafe {
            if !self.dpy.is_null() {
                XCloseDisplay(self.dpy);
            }
        }
    }
}

// ============================================================================
// Configuration & Dynamic Target Discovery
// ============================================================================

#[derive(Clone)]
struct TargetCfg {
    protocol: String, // "rdp" or "moonlight"
    host_ip: String,
    host_name: String,
    app: String,
    rdp_user: String,
    rdp_domain: String, // "." for Windows local accounts
    rdp_mode: String,   // "auto", "smooth", "low"
    hotkey: Option<char>,
    workspace: u32, // 0-indexed X11 desktop
    bitrate: u32,   // Kbps (moonlight)
    codec: String,  // AV1, HEVC, H.264, auto (moonlight)
    fps: u32,       // moonlight
    resolution: String,
    packet_size: u32,
    auto_warm: bool,
    vsync: bool,
    frame_pacing: bool,
    absolute_mouse: bool,
}

impl TargetCfg {
    fn default_for(name: &str, workspace: u32) -> Self {
        Self {
            protocol: "rdp".to_string(),
            host_ip: String::new(),
            host_name: name.to_string(),
            app: "Desktop".to_string(),
            rdp_user: env::var("USER").unwrap_or_else(|_| "User".to_string()),
            rdp_domain: ".".to_string(),
            rdp_mode: "auto".to_string(),
            hotkey: None,
            workspace,
            bitrate: 10000,
            codec: "AV1".to_string(),
            fps: 60,
            resolution: "1920x1200".to_string(),
            packet_size: 1024,
            auto_warm: false,
            vsync: false,
            frame_pacing: false,
            absolute_mouse: true,
        }
    }

    fn is_rdp(&self) -> bool {
        self.protocol.eq_ignore_ascii_case("rdp")
    }

    fn rdp_wm_class(name: &str) -> String {
        format!("warpdesk-{}", name)
    }

    fn rdp_keyring_service(name: &str) -> String {
        format!("warpdesk-rdp-{}", name)
    }
}

#[derive(Clone)]
struct AppConfig {
    auto_warm: bool,
    order: Vec<String>,
    targets: HashMap<String, TargetCfg>,
}

fn config_path() -> PathBuf {
    let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(home).join(".config/warpdesk.conf")
}

fn runtime_dir() -> PathBuf {
    PathBuf::from(env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string()))
}

fn socket_path() -> PathBuf {
    runtime_dir().join("warpdesk.sock")
}

fn load_config() -> AppConfig {
    let mut cfg = AppConfig {
        auto_warm: false,
        order: Vec::new(),
        targets: HashMap::new(),
    };
    let path = config_path();
    let Ok(content) = fs::read_to_string(&path) else {
        return cfg;
    };
    let mut section = String::new();
    let mut next_ws = 4u32;

    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            if section != "general" && !section.is_empty() && !cfg.targets.contains_key(&section) {
                cfg.order.push(section.clone());
                cfg.targets
                    .insert(section.clone(), TargetCfg::default_for(&section, next_ws));
                next_ws += 1;
            }
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let k = k.trim();
            let v = v.trim();
            if section == "general" {
                if k == "auto_warm" {
                    cfg.auto_warm =
                        matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on");
                }
            } else if let Some(t) = cfg.targets.get_mut(&section) {
                match k {
                    "protocol" => t.protocol = v.to_ascii_lowercase(),
                    "host_ip" => t.host_ip = v.to_string(),
                    "host_name" => t.host_name = v.to_string(),
                    "app" => t.app = v.to_string(),
                    "rdp_user" => t.rdp_user = v.to_string(),
                    "rdp_domain" => t.rdp_domain = v.to_string(),
                    "rdp_mode" => t.rdp_mode = v.to_ascii_lowercase(),
                    "hotkey" => t.hotkey = v.chars().next().map(|c| c.to_ascii_lowercase()),
                    "workspace" => {
                        if let Ok(n) = v.parse::<u32>() {
                            t.workspace = n;
                        }
                    }
                    "bitrate" => {
                        if let Ok(n) = v.parse::<u32>() {
                            t.bitrate = n;
                        }
                    }
                    "codec" => t.codec = v.to_string(),
                    "fps" => {
                        if let Ok(n) = v.parse::<u32>() {
                            t.fps = n;
                        }
                    }
                    "resolution" => t.resolution = v.to_string(),
                    "packet_size" => {
                        if let Ok(n) = v.parse::<u32>() {
                            t.packet_size = n;
                        }
                    }
                    "auto_warm" => {
                        t.auto_warm =
                            matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on");
                    }
                    "vsync" => {
                        t.vsync =
                            matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on");
                    }
                    "frame_pacing" => {
                        t.frame_pacing =
                            matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on");
                    }
                    "absolute_mouse" => {
                        t.absolute_mouse =
                            matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on");
                    }
                    _ => {}
                }
            }
        }
    }
    cfg
}

fn set_config_key(target_section: &str, key: &str, value: &str) {
    let path = config_path();
    let Ok(content) = fs::read_to_string(&path) else {
        return;
    };
    let mut out = Vec::new();
    let mut cur_section = String::new();
    let mut updated = false;
    let mut section_end_idx: Option<usize> = None;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if cur_section == target_section && !updated {
                section_end_idx = Some(out.len());
            }
            cur_section = trimmed[1..trimmed.len() - 1].trim().to_ascii_lowercase();
            out.push(line.to_string());
            continue;
        }
        if cur_section == target_section {
            if let Some((k, _)) = trimmed.split_once('=') {
                if k.trim() == key {
                    out.push(format!("{} = {}", key, value));
                    updated = true;
                    continue;
                }
            }
        }
        out.push(line.to_string());
    }

    if !updated {
        if let Some(idx) = section_end_idx {
            out.insert(idx, format!("{} = {}", key, value));
        } else if cur_section == target_section {
            out.push(format!("{} = {}", key, value));
        } else {
            out.push(format!("\n[{}]\n{} = {}", target_section, key, value));
        }
    }
    let _ = fs::write(&path, out.join("\n") + "\n");
}

// ============================================================================
// Network Quality Auto-Detection (Wi-Fi signal + bitrate + metered + Tailscale + RTT)
// ============================================================================

#[allow(dead_code)]
#[derive(Clone, Debug)]
struct NetProbe {
    chosen_profile: String, // "smooth" or "low"
    summary: String,
    signal_dbm: Option<i32>,
    tx_mbps: Option<f32>,
    rx_mbps: Option<f32>,
    metered: bool,
    relayed: bool,
    direct: bool,
    rtt_avg_ms: Option<f32>,
    rtt_mdev_ms: Option<f32>,
    loss_pct: f32,
}

fn find_active_wifi_iface() -> Option<String> {
    let entries = fs::read_dir("/sys/class/net").ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.join("wireless").exists() {
            continue;
        }
        let operstate = fs::read_to_string(path.join("operstate"))
            .unwrap_or_default()
            .trim()
            .to_string();
        if operstate == "up" {
            if let Some(name) = entry.file_name().to_str() {
                return Some(name.to_string());
            }
        }
    }
    None
}

fn parse_first_f32(s: &str) -> Option<f32> {
    for tok in s.split_whitespace() {
        if let Ok(v) = tok.parse::<f32>() {
            return Some(v);
        }
    }
    None
}

fn detect_network_quality(host_ip: &str, mode_override: &str) -> NetProbe {
    let mut signal_dbm: Option<i32> = None;
    let mut tx_mbps: Option<f32> = None;
    let mut rx_mbps: Option<f32> = None;
    let mut metered = false;
    let mut relayed = false;
    let mut direct = false;
    let mut rtt_avg_ms: Option<f32> = None;
    let mut rtt_mdev_ms: Option<f32> = None;
    let mut loss_pct: f32 = 0.0;

    if let Some(iface) = find_active_wifi_iface() {
        if let Ok(out) = Command::new("iw").args(["dev", &iface, "link"]).output() {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                let t = line.trim();
                if let Some(rest) = t.strip_prefix("signal:") {
                    signal_dbm = parse_first_f32(rest).map(|v| v as i32);
                } else if let Some(rest) = t.strip_prefix("tx bitrate:") {
                    tx_mbps = parse_first_f32(rest);
                } else if let Some(rest) = t.strip_prefix("rx bitrate:") {
                    rx_mbps = parse_first_f32(rest);
                }
            }
        }
        if let Ok(out) = Command::new("nmcli")
            .args(["-t", "-f", "GENERAL.METERED", "dev", "show", &iface])
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                if let Some(val) = line.strip_prefix("GENERAL.METERED:") {
                    if val.trim().to_ascii_lowercase().starts_with("yes") {
                        metered = true;
                    }
                }
            }
        }
    }

    if let Ok(out) = Command::new("tailscale").arg("status").output() {
        let text = String::from_utf8_lossy(&out.stdout);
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

    if mode_override == "auto" {
        if let Ok(out) = Command::new("ping")
            .args(["-c", "3", "-i", "0.1", "-W", "1", host_ip])
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                if line.contains("packet loss") {
                    for part in line.split(',') {
                        let p = part.trim();
                        if let Some(pct_part) = p.strip_suffix("% packet loss") {
                            if let Ok(v) = pct_part.trim().parse::<f32>() {
                                loss_pct = v;
                            }
                        }
                    }
                } else if line.contains("min/avg/max/mdev") {
                    if let Some((_, rhs)) = line.split_once('=') {
                        let nums: Vec<f32> = rhs
                            .split_whitespace()
                            .next()
                            .unwrap_or("")
                            .split('/')
                            .filter_map(|n| n.parse::<f32>().ok())
                            .collect();
                        if nums.len() >= 4 {
                            rtt_avg_ms = Some(nums[1]);
                            rtt_mdev_ms = Some(nums[3]);
                        }
                    }
                }
            }
        }
    }

    if mode_override == "smooth" {
        return NetProbe {
            chosen_profile: "smooth".to_string(),
            summary: "Manual override: Smooth (AVC 4:4:4)".to_string(),
            signal_dbm,
            tx_mbps,
            rx_mbps,
            metered,
            relayed,
            direct,
            rtt_avg_ms,
            rtt_mdev_ms,
            loss_pct,
        };
    }
    if mode_override == "low" {
        return NetProbe {
            chosen_profile: "low".to_string(),
            summary: "Manual override: Bad Wi-Fi (Ultra-Light)".to_string(),
            signal_dbm,
            tx_mbps,
            rx_mbps,
            metered,
            relayed,
            direct,
            rtt_avg_ms,
            rtt_mdev_ms,
            loss_pct,
        };
    }

    let mut slow_reasons: Vec<String> = Vec::new();
    if relayed {
        slow_reasons.push("Tailscale relay".to_string());
    }
    if metered {
        slow_reasons.push("metered/hotspot".to_string());
    }
    if let Some(sig) = signal_dbm {
        if sig < -72 {
            slow_reasons.push(format!("weak Wi-Fi {} dBm", sig));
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
    if let Some(mdev) = rtt_mdev_ms {
        if mdev > 15.0 {
            slow_reasons.push(format!("{:.0} ms jitter", mdev));
        }
    }

    let chosen_profile = if slow_reasons.is_empty() {
        "smooth".to_string()
    } else {
        "low".to_string()
    };

    let mut details: Vec<String> = Vec::new();
    if let Some(sig) = signal_dbm {
        if let Some(rate) = tx_mbps.or(rx_mbps) {
            details.push(format!("Wi-Fi {} dBm ({:.0} Mbps)", sig, rate));
        } else {
            details.push(format!("Wi-Fi {} dBm", sig));
        }
    } else {
        details.push("Wired/LAN".to_string());
    }
    if let Some(avg) = rtt_avg_ms {
        let path_tag = if direct {
            "direct"
        } else if relayed {
            "relay"
        } else {
            "network"
        };
        details.push(format!("{:.0} ms {}", avg, path_tag));
    }
    let summary = if slow_reasons.is_empty() {
        details.join(" · ")
    } else {
        format!("{} ({})", details.join(" · "), slow_reasons.join(", "))
    };

    NetProbe {
        chosen_profile,
        summary,
        signal_dbm,
        tx_mbps,
        rx_mbps,
        metered,
        relayed,
        direct,
        rtt_avg_ms,
        rtt_mdev_ms,
        loss_pct,
    }
}

// ============================================================================
// Desktop Notifications, FreeRDP Binary Discovery & Keyring Management
// ============================================================================

fn notify_async(title: String, body: String) {
    thread::spawn(move || {
        let _ = Command::new("notify-send")
            .args([
                "-a",
                "WarpDesk",
                "-i",
                "preferences-desktop-remote-desktop",
                "-t",
                "3200",
                &title,
                &body,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    });
}

fn build_xfreerdp_command() -> Result<Command, String> {
    for bin in ["xfreerdp3", "xfreerdp"] {
        if let Ok(st) = Command::new("which")
            .arg(bin)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        {
            if st.success() {
                return Ok(Command::new(bin));
            }
        }
    }
    if let Ok(st) = Command::new("flatpak")
        .args(["info", "org.remmina.Remmina"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
    {
        if st.success() {
            let mut cmd = Command::new("flatpak");
            cmd.args(["run", "--command=xfreerdp", "org.remmina.Remmina"]);
            return Ok(cmd);
        }
    }
    Err("No FreeRDP client found (install freerdp or flatpak org.remmina.Remmina)".to_string())
}

fn get_rdp_password(target: &str, user: &str, host_name: &str) -> Option<String> {
    let service = TargetCfg::rdp_keyring_service(target);
    if let Ok(out) = Command::new("secret-tool")
        .args(["lookup", "service", &service, "user", user])
        .output()
    {
        if out.status.success() {
            let pw = String::from_utf8_lossy(&out.stdout)
                .trim_end_matches(&['\r', '\n'][..])
                .to_string();
            if !pw.is_empty() {
                return Some(pw);
            }
        }
    }

    let title = format!("{} RDP ({}) — saved to keyring", host_name, user);
    let out = Command::new("zenity")
        .args(["--password", "--title", &title])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let pw = String::from_utf8_lossy(&out.stdout)
        .trim_end_matches(&['\r', '\n'][..])
        .to_string();
    if pw.is_empty() {
        return None;
    }

    let label = format!("WarpDesk {} RDP ({})", host_name, user);
    if let Ok(mut child) = Command::new("secret-tool")
        .args(["store", "--label", &label, "service", &service, "user", user])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(pw.as_bytes());
        }
        let _ = child.wait();
    }
    Some(pw)
}

fn clear_rdp_password(target: &str, user: &str) {
    let service = TargetCfg::rdp_keyring_service(target);
    let _ = Command::new("secret-tool")
        .args(["clear", "service", &service, "user", user])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

// ============================================================================
// Session Manager
// ============================================================================

struct Session {
    pid: u32,
    window: Option<Window>,
    child: Option<Child>,
    started_at: Instant,
    protocol: String,
    active_profile: String,
}

struct State {
    config: AppConfig,
    sessions: HashMap<String, Session>,
    launching: HashSet<String>,
    manually_stopped: HashSet<String>,
    warm_backoff_until: HashMap<String, Instant>,
    last_local_desktop: u32,
    last_local_window: Option<Window>,
    last_action: Instant,
}

struct LaunchGuard {
    state: Arc<Mutex<State>>,
    target: String,
}

impl Drop for LaunchGuard {
    fn drop(&mut self) {
        if let Ok(mut st) = self.state.lock() {
            st.launching.remove(&self.target);
        }
    }
}

fn pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    unsafe { kill(pid as c_int, 0) == 0 }
}

fn host_reachable(ip: &str, port: u16) -> bool {
    let Ok(addr) = format!("{}:{}", ip, port).parse::<SocketAddr>() else {
        return false;
    };
    TcpStream::connect_timeout(&addr, Duration::from_millis(700)).is_ok()
}

impl State {
    fn new() -> Self {
        Self {
            config: load_config(),
            sessions: HashMap::new(),
            launching: HashSet::new(),
            manually_stopped: HashSet::new(),
            warm_backoff_until: HashMap::new(),
            last_local_desktop: 0,
            last_local_window: None,
            last_action: Instant::now() - Duration::from_secs(10),
        }
    }

    fn reload_config(&mut self) {
        self.config = load_config();
    }

    fn default_target(&self) -> Option<String> {
        self.config.order.first().cloned()
    }

    fn min_desktops(&self) -> u32 {
        self.config
            .targets
            .values()
            .map(|t| t.workspace + 1)
            .max()
            .unwrap_or(5)
    }

    fn is_remote_workspace(&self, desktop: u32) -> bool {
        self.config.targets.values().any(|t| t.workspace == desktop)
    }

    fn reap_dead(&mut self) {
        let mut dead: Vec<(String, String, String, Duration)> = Vec::new();
        for (name, sess) in self.sessions.iter_mut() {
            if let Some(child) = sess.child.as_mut() {
                if let Ok(Some(status)) = child.try_wait() {
                    dead.push((
                        name.clone(),
                        sess.protocol.clone(),
                        format!("{}", status),
                        sess.started_at.elapsed(),
                    ));
                    continue;
                }
            }
            if sess.pid != 0 && !pid_alive(sess.pid) {
                dead.push((
                    name.clone(),
                    sess.protocol.clone(),
                    "exited".to_string(),
                    sess.started_at.elapsed(),
                ));
            }
        }
        unsafe {
            while waitpid(-1, std::ptr::null_mut(), WNOHANG) > 0 {}
        }
        for (name, protocol, reason, lived) in dead {
            let log_path = runtime_dir().join(format!("warpdesk-{}-{}.log", protocol, name));
            let full_log = fs::read_to_string(&log_path).unwrap_or_default();
            let tail = full_log
                .lines()
                .rev()
                .take(4)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join(" | ");
            eprintln!(
                "[warpdesk] session {} ({}) exited ({}, lived {:.1}s) tail: {}",
                name,
                protocol,
                reason,
                lived.as_secs_f64(),
                tail
            );
            self.sessions.remove(&name);

            if protocol == "rdp" {
                if full_log.contains("ERRCONNECT_LOGON_FAILURE") {
                    if let Some(cfg) = self.config.targets.get(&name) {
                        clear_rdp_password(&name, &cfg.rdp_user);
                        notify_async(
                            format!("{} RDP · Wrong Password", cfg.host_name),
                            "Cleared saved password from keyring. Trigger shortcut again to re-enter."
                                .to_string(),
                        );
                    }
                } else if full_log.contains("ERRCONNECT_ACCOUNT_LOCKED_OUT") {
                    if let Some(cfg) = self.config.targets.get(&name) {
                        notify_async(
                            format!("{} RDP · Account Locked", cfg.host_name),
                            "Windows temporarily locked the account after failed logins."
                                .to_string(),
                        );
                    }
                }
            }

            if let Some(cfg) = self.config.targets.get(&name) {
                if let Ok(x11) = X11::open() {
                    if x11.current_desktop() == cfg.workspace {
                        x11.switch_desktop(self.last_local_desktop);
                    }
                }
            }
            let backoff = if lived > Duration::from_secs(20) {
                Duration::from_secs(2)
            } else {
                Duration::from_secs(45)
            };
            self.warm_backoff_until.insert(name, Instant::now() + backoff);
        }
    }

    fn sync_existing_session(&mut self, x11: &X11, name: &str) -> Option<(u32, Option<Window>)> {
        self.reap_dead();
        let cfg = self.config.targets.get(name)?.clone();

        if cfg.is_rdp() {
            let wm_class = TargetCfg::rdp_wm_class(name);
            let live_wins = x11.find_windows_by_wm_class(&wm_class);
            if let Some(sess) = self.sessions.get_mut(name) {
                if let Some(&w) = live_wins.first() {
                    sess.window = Some(w);
                    return Some((sess.pid, Some(w)));
                }
                if sess.pid != 0 && pid_alive(sess.pid) {
                    sess.window = None;
                    return Some((sess.pid, None));
                }
                self.sessions.remove(name);
                return None;
            }
            if let Some(&w) = live_wins.first() {
                self.sessions.insert(
                    name.to_string(),
                    Session {
                        pid: 0,
                        window: Some(w),
                        child: None,
                        started_at: Instant::now() - Duration::from_secs(60),
                        protocol: "rdp".to_string(),
                        active_profile: "rdp".to_string(),
                    },
                );
                return Some((0, Some(w)));
            }
            return None;
        }

        if let Some(sess) = self.sessions.get_mut(name) {
            if sess.window.is_none() || !x11.client_list().contains(&sess.window.unwrap()) {
                sess.window = x11.find_window_by_pid(sess.pid);
            }
            return Some((sess.pid, sess.window));
        }
        if let Some((pid, win)) =
            x11.find_moonlight_window_by_target(&cfg.host_ip, &cfg.host_name, &cfg.app)
        {
            self.sessions.insert(
                name.to_string(),
                Session {
                    pid,
                    window: Some(win),
                    child: None,
                    started_at: Instant::now() - Duration::from_secs(60),
                    protocol: "moonlight".to_string(),
                    active_profile: "moonlight".to_string(),
                },
            );
            return Some((pid, Some(win)));
        }
        None
    }

    fn spawn_rdp(
        &mut self,
        name: &str,
        cfg: &TargetCfg,
        password: &str,
        probe: &NetProbe,
    ) -> Result<u32, String> {
        let log_path = runtime_dir().join(format!("warpdesk-rdp-{}.log", name));
        let log_out = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&log_path)
            .ok();
        let log_err = log_out.as_ref().and_then(|f| f.try_clone().ok());

        let wm_class = TargetCfg::rdp_wm_class(name);
        let is_low = probe.chosen_profile == "low";
        let title = if is_low {
            format!("{} - RDP (Bad Wi-Fi)", cfg.host_name)
        } else {
            format!("{} - RDP (Smooth)", cfg.host_name)
        };

        let mut cmd = build_xfreerdp_command()?;
        cmd.arg(format!("/v:{}", cfg.host_ip))
            .arg(format!("/u:{}", cfg.rdp_user))
            .arg(format!("/d:{}", cfg.rdp_domain))
            .arg("/from-stdin:force")
            .arg(format!("/wm-class:{}", wm_class))
            .arg(format!("/t:{}", title))
            .arg("+f")
            .arg("-decorations")
            .arg("-toggle-fullscreen")
            .arg("+dynamic-resolution")
            .arg("+clipboard")
            .arg("+auto-reconnect")
            .arg("/auto-reconnect-max-retries:3")
            .arg("/cert:tofu")
            .arg("/cache:bitmap:on,offscreen:on");

        if is_low {
            cmd.arg("/gfx:progressive:on")
                .arg("/network:broadband-low")
                .arg("/compression-level:2")
                .arg("-wallpaper")
                .arg("-themes")
                .arg("-window-drag")
                .arg("-menu-anims")
                .arg("/audio-mode:2");
        } else {
            cmd.arg("/gfx:AVC444:on,progressive:on")
                .arg("/network:auto")
                .arg("/sound:sys:pulse");
        }

        cmd.stdin(Stdio::piped())
            .stdout(log_out.map(Stdio::from).unwrap_or_else(Stdio::null))
            .stderr(log_err.map(Stdio::from).unwrap_or_else(Stdio::null));

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Failed to spawn xfreerdp: {}", e))?;

        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(password.as_bytes());
            let _ = stdin.write_all(b"\n");
            let _ = stdin.flush();
        }

        let pid = child.id();
        eprintln!(
            "[warpdesk] spawned RDP {} pid={} ({} user={} profile={} | {})",
            name, pid, cfg.host_ip, cfg.rdp_user, probe.chosen_profile, probe.summary
        );

        let notif_title = if is_low {
            format!("{} · Bad Wi-Fi (Ultra-Light)", cfg.host_name)
        } else {
            format!("{} · Smooth (AVC 4:4:4)", cfg.host_name)
        };
        notify_async(notif_title, probe.summary.clone());

        self.sessions.insert(
            name.to_string(),
            Session {
                pid,
                window: None,
                child: Some(child),
                started_at: Instant::now(),
                protocol: "rdp".to_string(),
                active_profile: probe.chosen_profile.clone(),
            },
        );
        Ok(pid)
    }

    fn spawn_moonlight(&mut self, name: &str) -> Result<u32, String> {
        self.reload_config();
        let cfg = self
            .config
            .targets
            .get(name)
            .ok_or_else(|| format!("Unknown target: {}", name))?
            .clone();

        let log_path = runtime_dir().join(format!("warpdesk-moonlight-{}.log", name));
        let log_out = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&log_path)
            .ok();
        let log_err = log_out.as_ref().and_then(|f| f.try_clone().ok());

        let mut cmd = Command::new("moonlight");
        cmd.env("QT_QPA_PLATFORM", "xcb")
            .env("SDL_VIDEO_X11_NET_WM_BYPASS_COMPOSITOR", "1")
            .env("vblank_mode", if cfg.vsync { "1" } else { "0" })
            .arg("stream")
            .arg(&cfg.host_ip)
            .arg(&cfg.app)
            .arg("--resolution")
            .arg(&cfg.resolution)
            .arg("--fps")
            .arg(cfg.fps.to_string())
            .arg("--bitrate")
            .arg(cfg.bitrate.to_string())
            .arg("--packet-size")
            .arg(cfg.packet_size.to_string())
            .arg("--display-mode")
            .arg("borderless")
            .arg("--video-decoder")
            .arg("hardware")
            .arg("--video-codec")
            .arg(&cfg.codec)
            .arg(if cfg.vsync { "--vsync" } else { "--no-vsync" })
            .arg(if cfg.frame_pacing {
                "--frame-pacing"
            } else {
                "--no-frame-pacing"
            })
            .arg(if cfg.absolute_mouse {
                "--absolute-mouse"
            } else {
                "--no-absolute-mouse"
            })
            .arg("--no-game-optimization")
            .arg("--mute-on-focus-loss")
            .arg("--capture-system-keys")
            .arg("fullscreen")
            .arg("--no-quit-after")
            .stdin(Stdio::null())
            .stdout(log_out.map(Stdio::from).unwrap_or_else(Stdio::null))
            .stderr(log_err.map(Stdio::from).unwrap_or_else(Stdio::null));

        let child = cmd
            .spawn()
            .map_err(|e| format!("Failed to spawn moonlight: {}", e))?;
        let pid = child.id();
        self.sessions.insert(
            name.to_string(),
            Session {
                pid,
                window: None,
                child: Some(child),
                started_at: Instant::now(),
                protocol: "moonlight".to_string(),
                active_profile: "moonlight".to_string(),
            },
        );
        Ok(pid)
    }
}

fn place_window_async(
    state: Arc<Mutex<State>>,
    name: String,
    pid: u32,
    wm_class: Option<String>,
    target_ws: u32,
    restore_local: Option<(u32, Option<Window>)>,
) {
    thread::spawn(move || {
        let Ok(x11) = X11::open() else {
            return;
        };
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut pinned_win: Option<Window> = None;
        let mut stable_ticks = 0u32;

        while Instant::now() < deadline {
            if pid != 0 && !pid_alive(pid) {
                break;
            }
            let wins = if let Some(ref cls) = wm_class {
                x11.find_windows_by_wm_class(cls)
            } else {
                x11.find_windows_by_pid(pid)
            };
            let mut moved_any = false;
            for &win in &wins {
                let is_target_win = if wm_class.is_some() {
                    true
                } else {
                    x11.window_name(win).contains(" - Moonlight")
                };
                if x11.window_desktop(win) != Some(target_ws) {
                    x11.move_window_to_desktop(win, target_ws);
                    moved_any = true;
                }
                if is_target_win {
                    if pinned_win != Some(win) {
                        x11.set_fullscreen(win);
                        if restore_local.is_none() && x11.current_desktop() == target_ws {
                            x11.activate_window(win);
                        }
                        pinned_win = Some(win);
                        stable_ticks = 0;
                    }
                    if let Ok(mut st) = state.lock() {
                        if let Some(sess) = st.sessions.get_mut(&name) {
                            if sess.pid == pid {
                                sess.window = Some(win);
                            }
                        }
                    }
                }
            }

            if let Some((orig_ws, orig_win)) = restore_local {
                if moved_any || x11.current_desktop() != orig_ws {
                    if x11.current_desktop() != orig_ws {
                        x11.switch_desktop(orig_ws);
                    }
                    if let Some(ow) = orig_win {
                        if x11.client_list().contains(&ow) {
                            x11.activate_window(ow);
                        }
                    }
                }
            } else if moved_any {
                if let Some(sw) = pinned_win {
                    if x11.current_desktop() == target_ws {
                        x11.set_fullscreen(sw);
                        x11.activate_window(sw);
                    }
                }
            }

            if let Some(sw) = pinned_win {
                if x11.window_desktop(sw) == Some(target_ws) {
                    stable_ticks += 1;
                    if stable_ticks >= 25 {
                        eprintln!(
                            "[warpdesk] pinned {} win=0x{:x} on ws={}",
                            name, sw, target_ws
                        );
                        break;
                    }
                } else {
                    stable_ticks = 0;
                }
                thread::sleep(Duration::from_millis(30));
            } else {
                thread::sleep(Duration::from_millis(15));
            }
        }
    });
}

fn stop_target_locked(st: &mut State, x11: &X11, target: &str) -> bool {
    let cur = x11.current_desktop();
    let ws = st.config.targets.get(target).map(|c| c.workspace);
    if let Some((pid, opt_win)) = st.sync_existing_session(x11, target) {
        if let Some(w) = opt_win {
            x11.close_window(w);
        }
        if pid != 0 {
            unsafe {
                kill(pid as c_int, SIGTERM);
            }
        }
        st.sessions.remove(target);
        if ws == Some(cur) {
            x11.switch_desktop_reliable(st.last_local_desktop, opt_win);
        }
        true
    } else {
        false
    }
}

fn launch_rdp_cold(
    state: &Arc<Mutex<State>>,
    x11: &X11,
    target: &str,
    cfg: &TargetCfg,
    mode_override: Option<&str>,
    leaving_win: Option<Window>,
) -> String {
    {
        let mut st = state.lock().unwrap();
        if !st.launching.insert(target.to_string()) {
            return format!("ok already_launching {}\n", target);
        }
    }
    let _guard = LaunchGuard {
        state: state.clone(),
        target: target.to_string(),
    };

    if cfg.host_ip.is_empty() {
        return format!("err target {} has no host_ip configured\n", target);
    }

    if !host_reachable(&cfg.host_ip, 3389) {
        notify_async(
            format!("{} Unreachable", cfg.host_name),
            format!("Could not reach {}:3389 over Tailscale/LAN.", cfg.host_ip),
        );
        return format!("err unreachable {}\n", cfg.host_ip);
    }

    let Some(password) = get_rdp_password(target, &cfg.rdp_user, &cfg.host_name) else {
        return "err password_cancelled\n".to_string();
    };

    let effective_mode = mode_override.unwrap_or(&cfg.rdp_mode);
    let probe = detect_network_quality(&cfg.host_ip, effective_mode);

    x11.switch_desktop_reliable(cfg.workspace, leaving_win);

    let mut st = state.lock().unwrap();
    match st.spawn_rdp(target, cfg, &password, &probe) {
        Ok(pid) => {
            let wm_class = TargetCfg::rdp_wm_class(target);
            place_window_async(
                state.clone(),
                target.to_string(),
                pid,
                Some(wm_class),
                cfg.workspace,
                None,
            );
            format!(
                "ok launch_rdp {} profile={} pid={} ({})\n",
                target, probe.chosen_profile, pid, probe.summary
            )
        }
        Err(e) => format!("err {}\n", e),
    }
}

fn resolve_target(state: &Arc<Mutex<State>>, arg: Option<&str>) -> Option<String> {
    if let Some(t) = arg {
        return Some(t.to_ascii_lowercase());
    }
    let mut st = state.lock().unwrap();
    st.reload_config();
    st.default_target()
}

fn handle_command(state: &Arc<Mutex<State>>, x11: &X11, raw_cmd: &str) -> String {
    let t0 = Instant::now();
    let parts: Vec<&str> = raw_cmd.trim().split_whitespace().collect();
    if parts.is_empty() {
        return "err empty\n".to_string();
    }

    let reply = match parts[0] {
        "focus" | "toggle" => {
            let Some(target) = resolve_target(state, parts.get(1).copied()) else {
                return "err no targets configured in ~/.config/warpdesk.conf\n".to_string();
            };
            let mode_override = parts.get(2).copied();

            let (cfg, existing, leaving_win) = {
                let mut st = state.lock().unwrap();
                st.reload_config();
                st.manually_stopped.remove(&target);
                let Some(cfg) = st.config.targets.get(&target).cloned() else {
                    return format!("err unknown target {}\n", target);
                };
                x11.ensure_desktops(st.min_desktops());
                let cur = x11.current_desktop();

                if cur == cfg.workspace {
                    if let Some((_pid, Some(win))) = st.sync_existing_session(x11, &target) {
                        x11.set_fullscreen(win);
                        x11.activate_window(win);
                        return format!(
                            "ok already_on {} ({:.2}ms)\n",
                            target,
                            t0.elapsed().as_secs_f64() * 1000.0
                        );
                    }
                }

                if !st.is_remote_workspace(cur) {
                    st.last_local_desktop = cur;
                    st.last_local_window = x11.active_window();
                }

                let leaving = x11.active_window().filter(|&w| x11.is_remote_window(w));
                let existing = st.sync_existing_session(x11, &target);
                (cfg, existing, leaving)
            };

            if let Some((pid, opt_win)) = existing {
                if let Some(win) = opt_win {
                    if x11.window_desktop(win) != Some(cfg.workspace) {
                        x11.move_window_to_desktop(win, cfg.workspace);
                    }
                }
                x11.switch_desktop_reliable(cfg.workspace, leaving_win);
                if let Some(win) = opt_win {
                    x11.activate_window(win);
                    x11.set_fullscreen(win);
                } else {
                    let wm_class = if cfg.is_rdp() {
                        Some(TargetCfg::rdp_wm_class(&target))
                    } else {
                        None
                    };
                    place_window_async(
                        state.clone(),
                        target.clone(),
                        pid,
                        wm_class,
                        cfg.workspace,
                        None,
                    );
                }
                format!(
                    "ok switch {} instant ({:.2}ms)\n",
                    target,
                    t0.elapsed().as_secs_f64() * 1000.0
                )
            } else if cfg.is_rdp() {
                launch_rdp_cold(state, x11, &target, &cfg, mode_override, leaving_win)
            } else {
                x11.switch_desktop_reliable(cfg.workspace, leaving_win);
                let mut st = state.lock().unwrap();
                match st.spawn_moonlight(&target) {
                    Ok(pid) => {
                        place_window_async(
                            state.clone(),
                            target.clone(),
                            pid,
                            None,
                            cfg.workspace,
                            None,
                        );
                        format!("ok launch {} pid={}\n", target, pid)
                    }
                    Err(e) => format!("err {}\n", e),
                }
            }
        }
        "reconnect" => {
            let Some(target) = resolve_target(state, parts.get(1).copied()) else {
                return "err no targets configured\n".to_string();
            };
            let mode_arg = parts.get(2).copied();
            if let Some(m) = mode_arg {
                if matches!(m, "auto" | "smooth" | "low") {
                    set_config_key(&target, "rdp_mode", m);
                }
            }
            let (cfg, leaving_win) = {
                let mut st = state.lock().unwrap();
                st.reload_config();
                let Some(cfg) = st.config.targets.get(&target).cloned() else {
                    return format!("err unknown target {}\n", target);
                };
                x11.ensure_desktops(st.min_desktops());
                let cur = x11.current_desktop();
                if !st.is_remote_workspace(cur) {
                    st.last_local_desktop = cur;
                    st.last_local_window = x11.active_window();
                }
                let leaving = x11.active_window().filter(|&w| x11.is_remote_window(w));
                stop_target_locked(&mut st, x11, &target);
                (cfg, leaving)
            };
            thread::sleep(Duration::from_millis(350));
            if cfg.is_rdp() {
                launch_rdp_cold(state, x11, &target, &cfg, mode_arg, leaving_win)
            } else {
                handle_command(state, x11, &format!("focus {}", target))
            }
        }
        "mode" => {
            let Some(target) = resolve_target(state, parts.get(1).copied()) else {
                return "err no targets configured\n".to_string();
            };
            let arg = parts.get(2).copied().unwrap_or("status");
            let mut st = state.lock().unwrap();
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
            let Some(target) = resolve_target(state, parts.get(1).copied()) else {
                return "err no targets configured\n".to_string();
            };
            let cfg = {
                let mut st = state.lock().unwrap();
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
            let Some(target) = resolve_target(state, parts.get(1).copied()) else {
                return "err no targets configured\n".to_string();
            };
            let user = {
                let st = state.lock().unwrap();
                st.config
                    .targets
                    .get(&target)
                    .map(|c| c.rdp_user.clone())
                    .unwrap_or_default()
            };
            if !user.is_empty() {
                clear_rdp_password(&target, &user);
            }
            notify_async(
                format!("{} RDP Password Cleared", target),
                "Next connection will prompt for your password once.".to_string(),
            );
            format!("ok cleared_password {}\n", target)
        }
        "local" => {
            let mut st = state.lock().unwrap();
            let cur = x11.current_desktop();
            let leaving_win = x11.active_window().filter(|&w| x11.is_remote_window(w));
            let back = if st.is_remote_workspace(cur) {
                st.last_local_desktop
            } else {
                st.last_local_desktop = cur;
                cur
            };
            x11.switch_desktop_reliable(back, leaving_win);
            if let Some(bw) = st.last_local_window {
                if x11.client_list().contains(&bw) {
                    x11.activate_window(bw);
                }
            }
            format!(
                "ok local {} ({:.2}ms)\n",
                back,
                t0.elapsed().as_secs_f64() * 1000.0
            )
        }
        "stop" => {
            let arg = parts.get(1).copied().unwrap_or("all");
            let mut st = state.lock().unwrap();
            st.reload_config();
            let list: Vec<String> = if arg == "all" {
                st.config.order.clone()
            } else {
                vec![arg.to_ascii_lowercase()]
            };
            let mut stopped = Vec::new();
            for target in list {
                st.manually_stopped.insert(target.clone());
                if stop_target_locked(&mut st, x11, &target) {
                    stopped.push(target);
                }
            }
            format!("ok stopped={}\n", stopped.join(","))
        }
        "status" => {
            let mut st = state.lock().unwrap();
            st.reload_config();
            let order = st.config.order.clone();
            let mut items = Vec::new();
            for name in order {
                let live = st.sync_existing_session(x11, &name).is_some();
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
    };

    if !raw_cmd.trim().starts_with("status") {
        eprintln!("[warpdesk] cmd={:?} -> {}", raw_cmd.trim(), reply.trim());
    }
    reply
}

fn set_power_profile_async(profile: &'static str) {
    thread::spawn(move || {
        let _ = Command::new("powerprofilesctl")
            .arg("set")
            .arg(profile)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    });
}

fn spawn_power_profile_watcher(state: Arc<Mutex<State>>) {
    thread::spawn(move || {
        let mut perf_active = false;
        loop {
            if let Ok(x11) = X11::open() {
                let (on_remote, remote_ws, local_ws) = {
                    let mut st = state.lock().unwrap();
                    st.reap_dead();
                    let cur = x11.current_desktop();
                    let rws: Vec<u32> = st.config.targets.values().map(|t| t.workspace).collect();
                    (rws.contains(&cur), rws, st.last_local_desktop)
                };

                for win in x11.client_list() {
                    if x11.is_remote_ws_intruder(win, &remote_ws) {
                        x11.move_window_to_desktop(win, local_ws);
                    }
                }

                if on_remote && !perf_active {
                    perf_active = true;
                    set_power_profile_async("performance");
                } else if !on_remote && perf_active {
                    perf_active = false;
                    set_power_profile_async("balanced");
                }
            }
            thread::sleep(Duration::from_millis(400));
        }
    });
}

// ============================================================================
// Evdev Keyboard Listener (bypasses fullscreen X11 keyboard grabs)
// ============================================================================

fn test_bit(bit: usize, array: &[u8]) -> bool {
    (array[bit / 8] & (1 << (bit % 8))) != 0
}

fn open_keyboards(log_devices: bool) -> Vec<File> {
    let mut files = Vec::new();
    let Ok(entries) = fs::read_dir("/dev/input") else {
        return files;
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with("event"))
                .unwrap_or(false)
        })
        .collect();
    paths.sort();

    for path in paths {
        let Ok(file) = OpenOptions::new().read(true).open(&path) else {
            continue;
        };
        let fd = file.as_raw_fd();
        let mut ev_bits = [0u8; 4];
        let mut key_bits = [0u8; (KEY_MAX / 8) + 1];
        unsafe {
            if ioctl(fd, eviocgbit(0, ev_bits.len()), ev_bits.as_mut_ptr()) < 0 {
                continue;
            }
            if !test_bit(EV_KEY as usize, &ev_bits) {
                continue;
            }
            if ioctl(
                fd,
                eviocgbit(EV_KEY as u32, key_bits.len()),
                key_bits.as_mut_ptr(),
            ) < 0
            {
                continue;
            }
        }
        if test_bit(KEY_H as usize, &key_bits)
            && test_bit(KEY_Q as usize, &key_bits)
            && test_bit(KEY_LEFTMETA as usize, &key_bits)
        {
            unsafe {
                let flags = fcntl(fd, F_GETFL, 0);
                if flags >= 0 {
                    fcntl(fd, F_SETFL, flags | O_NONBLOCK);
                }
            }
            if log_devices {
                eprintln!("[warpdesk] watching keyboard {:?}", path);
            }
            files.push(file);
        }
    }
    files
}

fn spawn_evdev_listener(state: Arc<Mutex<State>>) {
    thread::spawn(move || {
        let mut keyboards = open_keyboards(true);
        let mut last_rescan = Instant::now();
        let mut meta_l = false;
        let mut meta_r = false;
        let mut shift_l = false;
        let mut shift_r = false;
        let mut ctrl_l = false;
        let mut ctrl_r = false;
        let mut alt_l = false;
        let mut alt_r = false;

        let mut buf = [0u8; std::mem::size_of::<InputEvent>() * 16];

        loop {
            if keyboards.is_empty() || last_rescan.elapsed() > Duration::from_secs(10) {
                let fresh = open_keyboards(false);
                if fresh.len() != keyboards.len() {
                    keyboards = fresh;
                }
                last_rescan = Instant::now();
                if keyboards.is_empty() {
                    thread::sleep(Duration::from_secs(2));
                    continue;
                }
            }

            let mut pfds: Vec<PollFd> = keyboards
                .iter()
                .map(|f| PollFd {
                    fd: f.as_raw_fd(),
                    events: POLLIN,
                    revents: 0,
                })
                .collect();

            let ret = unsafe { poll(pfds.as_mut_ptr(), pfds.len() as c_ulong, 2000) };
            if ret <= 0 {
                continue;
            }

            let mut need_rescan = false;
            for (idx, pfd) in pfds.iter().enumerate() {
                if (pfd.revents & POLLIN) == 0 {
                    continue;
                }
                let f = &mut keyboards[idx];
                loop {
                    match f.read(&mut buf) {
                        Ok(n) if n >= std::mem::size_of::<InputEvent>() => {
                            let count = n / std::mem::size_of::<InputEvent>();
                            for i in 0..count {
                                let ev: InputEvent = unsafe {
                                    std::ptr::read_unaligned(
                                        buf.as_ptr()
                                            .add(i * std::mem::size_of::<InputEvent>())
                                            as *const InputEvent,
                                    )
                                };
                                if ev.type_ != EV_KEY {
                                    continue;
                                }
                                let pressed = ev.value != 0;
                                match ev.code {
                                    KEY_LEFTMETA => meta_l = pressed,
                                    KEY_RIGHTMETA => meta_r = pressed,
                                    KEY_LEFTSHIFT => shift_l = pressed,
                                    KEY_RIGHTSHIFT => shift_r = pressed,
                                    KEY_LEFTCTRL => ctrl_l = pressed,
                                    KEY_RIGHTCTRL => ctrl_r = pressed,
                                    KEY_LEFTALT => alt_l = pressed,
                                    KEY_RIGHTALT => alt_r = pressed,
                                    code if ev.value == 1 => {
                                        let meta = meta_l || meta_r;
                                        let shift = shift_l || shift_r;
                                        let ctrl = ctrl_l || ctrl_r;
                                        let alt = alt_l || alt_r;

                                        let cmd: Option<String> =
                                            if code == KEY_Q && ctrl && alt && shift && !meta {
                                                Some("local".to_string())
                                            } else if meta && shift && !ctrl && !alt {
                                                if code == KEY_L {
                                                    Some("local".to_string())
                                                } else {
                                                    let st = state.lock().unwrap();
                                                    st.config.targets.iter().find_map(|(name, cfg)| {
                                                        cfg.hotkey
                                                            .and_then(char_to_evdev_key)
                                                            .filter(|&k| k == code)
                                                            .map(|_| format!("focus {}", name))
                                                    })
                                                }
                                            } else {
                                                None
                                            };

                                        if let Some(cmd) = cmd {
                                            if let Ok(x11) = X11::open() {
                                                let on_remote = x11
                                                    .active_window()
                                                    .map(|w| x11.is_remote_window(w))
                                                    .unwrap_or(false)
                                                    || {
                                                        let st = state.lock().unwrap();
                                                        st.is_remote_workspace(
                                                            x11.current_desktop(),
                                                        )
                                                    };
                                                if on_remote {
                                                    let allow = {
                                                        let mut st = state.lock().unwrap();
                                                        if st.last_action.elapsed()
                                                            > Duration::from_millis(200)
                                                        {
                                                            st.last_action = Instant::now();
                                                            true
                                                        } else {
                                                            false
                                                        }
                                                    };
                                                    if allow {
                                                        eprintln!(
                                                            "[warpdesk] evdev hotkey -> {}",
                                                            cmd
                                                        );
                                                        let _ = handle_command(&state, &x11, &cmd);
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                        Ok(_) => break,
                        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                        Err(_) => {
                            need_rescan = true;
                            break;
                        }
                    }
                }
            }
            if need_rescan {
                keyboards = open_keyboards(true);
            }
        }
    });
}

// ============================================================================
// Daemon & CLI entrypoints
// ============================================================================

fn run_daemon() -> Result<(), String> {
    let sock = socket_path();
    let _ = fs::remove_file(&sock);
    let listener =
        UnixListener::bind(&sock).map_err(|e| format!("Failed to bind {:?}: {}", sock, e))?;

    let state = Arc::new(Mutex::new(State::new()));
    if let Ok(x11) = X11::open() {
        let mut st = state.lock().unwrap();
        x11.ensure_desktops(st.min_desktops());
        let order = st.config.order.clone();
        for name in order {
            if let Some((_pid, Some(win))) = st.sync_existing_session(&x11, &name) {
                if let Some(cfg) = st.config.targets.get(&name) {
                    if x11.window_desktop(win) != Some(cfg.workspace)
                        && x11.current_desktop() != x11.window_desktop(win).unwrap_or(99)
                    {
                        x11.move_window_to_desktop(win, cfg.workspace);
                    }
                }
            }
        }
    }

    spawn_evdev_listener(state.clone());
    spawn_power_profile_watcher(state.clone());

    eprintln!("[warpdesk] daemon ready on {:?}", sock);

    for stream in listener.incoming() {
        let Ok(mut stream) = stream else {
            continue;
        };
        let state_cl = state.clone();
        thread::spawn(move || {
            let mut line = String::new();
            let mut reader = BufReader::new(&stream);
            if reader.read_line(&mut line).is_ok() {
                let reply = if let Ok(x11) = X11::open() {
                    let trimmed = line.trim();
                    let is_switch = trimmed.starts_with("focus")
                        || trimmed.starts_with("toggle")
                        || trimmed == "local";
                    let allow = if is_switch {
                        let mut st = state_cl.lock().unwrap();
                        if st.last_action.elapsed() > Duration::from_millis(150) {
                            st.last_action = Instant::now();
                            true
                        } else {
                            false
                        }
                    } else {
                        true
                    };
                    if allow {
                        handle_command(&state_cl, &x11, trimmed)
                    } else {
                        "ok debounced\n".to_string()
                    }
                } else {
                    "err x11 unavailable\n".to_string()
                };
                let _ = stream.write_all(reply.as_bytes());
            }
        });
    }
    Ok(())
}

fn send_to_daemon(cmd: &str) -> Option<String> {
    let sock = socket_path();
    let mut stream = UnixStream::connect(sock).ok()?;
    let timeout = if cmd.starts_with("focus") || cmd.starts_with("reconnect") {
        Duration::from_secs(60)
    } else {
        Duration::from_secs(5)
    };
    let _ = stream.set_read_timeout(Some(timeout));
    stream.write_all(format!("{}\n", cmd).as_bytes()).ok()?;
    let mut resp = String::new();
    let mut reader = BufReader::new(stream);
    reader.read_line(&mut resp).ok()?;
    Some(resp)
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!(
            "Usage: warpdesk <daemon|focus [target] [auto|smooth|low]|local|reconnect [target] [auto|smooth|low]|mode [target] [auto|smooth|low|status]|netcheck [target]|clear-password [target]|stop [target|all]|status>"
        );
        std::process::exit(2);
    }

    if args[0] == "daemon" {
        if let Err(e) = run_daemon() {
            eprintln!("warpdesk daemon error: {}", e);
            std::process::exit(1);
        }
        return;
    }

    let cmd = args.join(" ");
    if let Some(resp) = send_to_daemon(&cmd) {
        print!("{}", resp);
        return;
    }

    let state = Arc::new(Mutex::new(State::new()));
    match X11::open() {
        Ok(x11) => {
            let resp = handle_command(&state, &x11, &cmd);
            print!("{}", resp);
            if resp.contains("launch") {
                thread::sleep(Duration::from_secs(4));
            }
        }
        Err(e) => {
            eprintln!("err {}", e);
            std::process::exit(1);
        }
    }
}
