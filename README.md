<div align="center">

# WarpDesk

**Instant, borderless remote desktop workspace switching for Linux (X11) → Windows.**  
Zero-dependency Rust daemon · Kernel-level `evdev` escape · Automatic Wi-Fi & latency adaptation.

![WarpDesk instant workspace switching](docs/media/hero-switch.gif)

</div>

---

## Why WarpDesk?

Game-streaming tools (Moonlight / Sunshine / Apollo) push continuous high-bitrate video — great for 60 FPS gaming, brutal on rough Wi-Fi or hotspots where 1–2% packet loss causes freezes and blurry text.

For **coding, browsers, office apps, and daily desktop work**, **Windows RDP (FreeRDP 3 + GPU AVC 4:4:4)** caches UI bitmaps and glyphs locally, renders your cursor at **0 ms locally**, and stays razor-sharp down to ~0.5 Mbps. WarpDesk wraps it into an **instant, zero-border dedicated workspace** that feels native:

- **Instant `<10 ms` switching** — lives on dedicated Workspace 5; bounce back and forth without disconnecting.
- **0 px borders, 0 toolbars** — native 1:1 fullscreen (`+f -decorations`), `Alt+Tab` and `Super` stay inside Windows.
- **Never trapped by keyboard grabs** — reads `/dev/input/event*` via Linux `evdev` so `Ctrl+Alt+Shift+Q` snaps back to Linux instantly even while fullscreen RDP grabs X11.
- **Auto Wi-Fi & latency detection** — probes Wi-Fi signal, link rate, metered/hotspot status, Tailscale direct vs DERP relay, and ping RTT/jitter in ~250 ms before every connect.
- **1-time OS keyring login** — prompts once via `zenity`, saves encrypted in GNOME Keyring (`secret-tool`), pipes via stdin (`/from-stdin:force`), and auto-clears on bad auth so Windows never locks your account.
- **Zero-dependency Rust** — single ~500 KB binary using raw X11 + POSIX FFI, zero external crates, plus optional `powerprofilesctl` auto-boost.

---

## Auto Wi-Fi & Latency Adaptation

![Automatic Wi-Fi and latency quality detection](docs/media/auto-wifi.gif)

Before connecting, WarpDesk runs a ~250 ms probe (`iw` + `nmcli` + `tailscale` + 3-packet `ping`) and selects the best FreeRDP profile automatically:

| Profile | Triggered when | FreeRDP settings |
|---|---|---|
| **Smooth (AVC 4:4:4)** | Fast Wi-Fi / LAN & direct low-latency link | Hardware GPU AVC 4:4:4, UDP + TCP multitransport, ~60 FPS, ClearType, PulseAudio, clipboard |
| **Bad Wi-Fi (Ultra-Light)** | Signal `< -72 dBm`, rate `< 80 Mbps`, metered/hotspot, Tailscale `relay`, loss `> 0%`, RTT `> 45 ms`, or jitter `> 15 ms` | GFX RFX Progressive, `broadband-low`, compression L2, wallpaper/animations/audio off (~0.3–1.5 Mbps) |

Switch modes mid-session anytime from the tray icon or CLI (`warpdesk reconnect workstation low` / `smooth` / `auto`) — Windows reconnects to the exact same session with zero open apps lost.

---

## 2-Minute Setup

### 1. Windows Host (Windows 10/11 Pro — run once in Admin PowerShell)

Enables RDP + NLA, tunes GPU AVC 4:4:4 + UDP/TCP + ~60 FPS, and locks Windows Firewall port `3389` strictly to **Tailscale (`100.64.0.0/10`) and LAN**:

```powershell
irm https://raw.githubusercontent.com/zuhuHix/warpdesk/main/scripts/setup-windows.ps1 | iex
```

### 2. Linux Client (X11 — 1 command, interactive 4-question setup)

Builds the Rust binary, installs FreeRDP automatically via user Flatpak if missing (no `sudo` needed), sets up the `systemd --user` daemon + tray, and binds shortcuts on Cinnamon/GNOME:

```bash
curl -fsSL https://raw.githubusercontent.com/zuhuHix/warpdesk/main/scripts/install.sh | bash
```

> **Tip:** To allow `Ctrl+Alt+Shift+Q` to escape fullscreen RDP keyboard grabs via `/dev/input`, make sure your user is in the `input` group (`sudo usermod -aG input $USER`, then log out and back in once).

---

## Shortcuts & CLI

| Shortcut / Command | Action |
|---|---|
| **`Super + Shift + H`** *(configurable)* | Jump into Windows (connects in ~1 s first time, `<10 ms` after) |
| **`Ctrl + Alt + Shift + Q`** or **`Super + Shift + L`** | Snap back to your local Linux desktop (keeps RDP warm on WS 5) |
| `warpdesk netcheck` | Run the live Wi-Fi / Tailscale / RTT quality probe |
| `warpdesk reconnect [target] [auto\|smooth\|low]` | Re-detect network or force Smooth / Bad Wi-Fi mid-session |
| `warpdesk status` | Show live sessions and active profiles |
| `warpdesk stop [target\|all]` | Cleanly disconnect RDP session(s) |
| `warpdesk clear-password [target]` | Clear saved password from OS keyring |

---

## How It Works

![WarpDesk system architecture](docs/media/architecture.gif)

1. **Dedicated Workspace Isolation** — RDP stays pinned to Workspace 5 (`workspace = 4`, 0-indexed). Local apps opened on Workspace 5 are automatically moved back to your local workspace so nothing ever gets trapped behind fullscreen Windows.
2. **Flatpak-Safe Window Tracking** — Launches `xfreerdp` with a unique `/wm-class:warpdesk-<target>` so window tracking works reliably even inside Flatpak's PID namespace.
3. **Never Hijacks Your Physical Monitor** — `auto_warm = false` by default for RDP, so your laptop never locks your Windows PC's screen behind your back when sitting physically at it.
4. **Multi-Target Config** — Edit `~/.config/warpdesk.conf` (see [`config/warpdesk.conf.example`](config/warpdesk.conf.example)) to add additional Windows RDP or Linux Moonlight targets on separate workspaces and hotkeys.

---

## Re-rendering the Animations

All animations in this README are generated from code using [Remotion](https://www.remotion.dev/) in [`remotion/`](remotion/):

```bash
cd remotion
npm install
npm run render:all
```

## Uninstall

```bash
~/.local/share/warpdesk/scripts/uninstall.sh
```

## License

[MIT](LICENSE)
