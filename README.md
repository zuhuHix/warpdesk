<div align="center">

# WarpDesk

**Instant, borderless remote desktop switcher for Linux (X11) → Windows and Windows → Windows.**  
Zero-dependency Rust binary · Grab-escaping hotkeys (`evdev` / Win32 `WH_KEYBOARD_LL`) · Automatic Wi-Fi & latency adaptation.

![WarpDesk instant workspace switching](docs/media/hero-switch.gif)

</div>

---

## Why WarpDesk?

Game-streaming tools (Moonlight / Sunshine / Apollo) push continuous high-bitrate video — great for 60 FPS gaming, brutal on rough Wi-Fi or hotspots where 1–2% packet loss causes freezes and blurry text.

For **coding, browsers, office apps, and daily desktop work**, **Windows RDP (FreeRDP 3 on Linux / native `mstsc.exe` on Windows + GPU AVC 4:4:4)** caches UI bitmaps and glyphs locally, renders your cursor at **0 ms locally**, and stays razor-sharp down to ~0.5 Mbps. WarpDesk turns it into an **instant, zero-border switcher** that feels native on both Linux and Windows clients:

- **Instant `<10 ms` switching** — bounce between your local desktop and remote Windows without disconnecting.
- **0 px borders, 0 toolbars** — true borderless fullscreen (`+f -decorations` on Linux, `displayconnectionbar:i:0` on Windows); `Alt+Tab` and `Win`/`Super` stay inside remote Windows.
- **Never trapped by keyboard grabs** — uses Linux `/dev/input` `evdev` and Win32 `WH_KEYBOARD_LL` (auto-rehooked above `mstsc.exe`) so `Ctrl+Alt+Shift+Q` always snaps back to your local desktop instantly.
- **Auto Wi-Fi & latency detection** — probes Wi-Fi signal, link rate, metered/hotspot status, Tailscale direct vs DERP relay, and ping RTT/jitter before every connect.
- **1-time encrypted OS login** — GNOME Keyring (`secret-tool`) on Linux, Windows Credential Manager (`cmdkey` / DPAPI) on Windows.
- **Zero-dependency Rust** — single ~400 KB binary using raw X11/POSIX or Win32 FFI (including a built-in native Windows system tray + balloon notifications).

---

## Auto Wi-Fi & Latency Adaptation

![Automatic Wi-Fi and latency quality detection](docs/media/auto-wifi.gif)

Before connecting, WarpDesk probes your network (`iw`/`nmcli` on Linux, `netsh wlan` on Windows, plus `tailscale status` and 3-packet `ping`) and picks the right RDP profile automatically:

| Profile | Triggered when | RDP settings |
|---|---|---|
| **Smooth (AVC 4:4:4)** | Fast Wi-Fi / LAN & direct low-latency link | Hardware GPU AVC 4:4:4, UDP + TCP multitransport, ~60 FPS, ClearType, audio, clipboard |
| **Bad Wi-Fi (Ultra-Light)** | Weak Wi-Fi (`< -72 dBm` / `< 55%`), rate `< 80 Mbps`, metered/hotspot, Tailscale `relay`, loss `> 0%`, RTT `> 45 ms`, or jitter `> 15 ms` | Progressive low-bandwidth mode (~0.3–1.5 Mbps), wallpaper/animations/audio off, 0 ms local cursor |

Switch modes mid-session anytime from the tray icon or CLI (`warpdesk reconnect workstation low` / `smooth` / `auto`) — Windows reconnects to the exact same session with zero open apps lost.

---

## 2-Minute Setup

### Step 1 — Remote Windows Host (Windows 10/11 Pro, Admin PowerShell)

Enables RDP + NLA, tunes GPU AVC 4:4:4 + UDP/TCP + ~60 FPS, and locks Windows Firewall port `3389` strictly to **Tailscale (`100.64.0.0/10`) and LAN**:

```powershell
irm https://raw.githubusercontent.com/zuhuHix/warpdesk/main/scripts/setup-windows.ps1 | iex
```

### Step 2 — Choose Your Client

#### Option A: Windows Client (Windows → Windows — zero dependencies, downloads prebuilt `warpdesk.exe`)

```powershell
irm https://raw.githubusercontent.com/zuhuHix/warpdesk/main/scripts/install-windows.ps1 | iex
```

- Downloads prebuilt `warpdesk.exe` from GitHub Releases (no Rust install needed), adds it to `PATH`, runs a 4-question setup (auto-listing Tailscale Windows peers), optionally saves your password encrypted in Windows Credential Manager, and starts the native system tray daemon at login.

#### Option B: Linux Client (X11 — Cinnamon, GNOME, i3, XFCE, etc.)

```bash
curl -fsSL https://raw.githubusercontent.com/zuhuHix/warpdesk/main/scripts/install.sh | bash
```

- Compiles `warpdesk`, installs FreeRDP automatically via rootless user Flatpak if missing (no `sudo` needed), sets up `systemd --user` + tray, and auto-binds Cinnamon/GNOME shortcuts.
- **Tip:** Make sure your user is in the `input` group (`sudo usermod -aG input $USER`, then log out and back in once) so `evdev` can escape fullscreen RDP keyboard grabs.

---

## Shortcuts & CLI

| Shortcut / Command | Action |
|---|---|
| **`Super/Win + Shift + H`** *(configurable)* | Jump into remote Windows (~1 s first launch, `<10 ms` after) |
| **`Ctrl + Alt + Shift + Q`** or **`Super/Win + Shift + L`** | Snap back to your local desktop (keeps RDP warm) |
| `warpdesk netcheck` | Run the live Wi-Fi / Tailscale / RTT quality probe |
| `warpdesk reconnect [target] [auto\|smooth\|low]` | Re-detect network or force Smooth / Bad Wi-Fi mid-session |
| `warpdesk status` | Show live sessions and active profiles |
| `warpdesk stop [target\|all]` | Cleanly disconnect RDP session(s) |
| `warpdesk clear-password [target]` | Clear saved credentials from OS keyring / Credential Manager |

---

## How It Works

![WarpDesk cross-platform system architecture](docs/media/architecture.gif)

| Feature | Linux (X11) Client | Windows Client |
|---|---|---|
| **RDP Client** | FreeRDP 3 (`xfreerdp3` / `xfreerdp` / Flatpak) | Built-in `mstsc.exe` (0 installs) |
| **Grab Escape** | Kernel `/dev/input` `evdev` listener | Win32 `WH_KEYBOARD_LL` (auto-rehooked above `mstsc`) |
| **Instant Switch** | Dedicated X11 Workspace 5 (EWMH) | Instant Win32 minimize / foreground restore |
| **Credentials** | GNOME Keyring (`secret-tool`) + stdin pipe | Windows Credential Manager (`cmdkey` / DPAPI) |
| **System Tray** | Lightweight GTK3/XApp tray | Built-in Win32 `Shell_NotifyIconW` + balloons |
| **Config Path** | `~/.config/warpdesk.conf` | `%APPDATA%\WarpDesk\warpdesk.conf` |

> **Never hijacks your physical monitor:** `auto_warm = false` by default for RDP, so your client never locks the remote Windows PC's physical screen behind your back when sitting directly at it.

---

## Re-rendering the Animations

All animations in this README are generated from code with [Remotion](https://www.remotion.dev/) in [`remotion/`](remotion/):

```bash
cd remotion && npm install && npm run render:all
```

## Uninstall

- **Linux:** `~/.local/share/warpdesk/scripts/uninstall.sh`
- **Windows:** `irm https://raw.githubusercontent.com/zuhuHix/warpdesk/main/scripts/uninstall-windows.ps1 | iex`

## License

[MIT](LICENSE)
