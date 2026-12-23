use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::PathBuf;

#[derive(Clone)]
pub struct TargetCfg {
    pub protocol: String, // "rdp" or "moonlight"
    pub host_ip: String,
    pub host_name: String,
    pub app: String,
    pub rdp_user: String,
    pub rdp_domain: String, // "." for Windows local accounts
    pub rdp_mode: String,   // "auto", "smooth", "low"
    pub hotkey: Option<char>,
    pub workspace: u32, // 0-indexed X11 desktop (Linux)
    pub bitrate: u32,   // Kbps (moonlight)
    pub codec: String,  // AV1, HEVC, H.264, auto (moonlight)
    pub fps: u32,       // moonlight
    pub resolution: String,
    pub packet_size: u32,
    pub auto_warm: bool,
    pub vsync: bool,
    pub frame_pacing: bool,
    pub absolute_mouse: bool,
}

impl TargetCfg {
    pub fn default_for(name: &str, workspace: u32) -> Self {
        let default_user = env::var("USER")
            .or_else(|_| env::var("USERNAME"))
            .unwrap_or_else(|_| "User".to_string());
        Self {
            protocol: "rdp".to_string(),
            host_ip: String::new(),
            host_name: name.to_string(),
            app: "Desktop".to_string(),
            rdp_user: default_user,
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

    #[cfg(unix)]
    pub fn is_rdp(&self) -> bool {
        self.protocol.eq_ignore_ascii_case("rdp")
    }

    #[cfg(unix)]
    pub fn rdp_wm_class(name: &str) -> String {
        format!("warpdesk-{}", name)
    }

    #[cfg(unix)]
    pub fn rdp_keyring_service(name: &str) -> String {
        format!("warpdesk-rdp-{}", name)
    }
}

#[derive(Clone)]
pub struct AppConfig {
    pub auto_warm: bool,
    pub order: Vec<String>,
    pub targets: HashMap<String, TargetCfg>,
}

pub fn config_path() -> PathBuf {
    #[cfg(windows)]
    {
        let base = env::var("APPDATA")
            .or_else(|_| env::var("USERPROFILE"))
            .unwrap_or_else(|_| ".".to_string());
        PathBuf::from(base).join("WarpDesk").join("warpdesk.conf")
    }
    #[cfg(not(windows))]
    {
        let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        PathBuf::from(home).join(".config/warpdesk.conf")
    }
}

pub fn load_config() -> AppConfig {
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

pub fn set_config_key(target_section: &str, key: &str, value: &str) {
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
