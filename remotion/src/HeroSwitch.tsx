import React from 'react';
import { AbsoluteFill, spring, useCurrentFrame, useVideoConfig } from 'remotion';
import { THEME, clamp01, easeInOutCubic } from './theme';

const KeyCap: React.FC<{ label: string; active: number; wide?: boolean }> = ({
  label,
  active,
  wide,
}) => {
  const pressY = active * 2.5;
  return (
    <div
      style={{
        display: 'inline-flex',
        alignItems: 'center',
        justifyContent: 'center',
        minWidth: wide ? 56 : 36,
        height: 32,
        padding: '0 10px',
        borderRadius: 7,
        fontFamily: THEME.fontMono,
        fontSize: 13,
        fontWeight: 600,
        letterSpacing: '0.02em',
        color: active > 0.35 ? '#0B1220' : THEME.text,
        background:
          active > 0.35
            ? THEME.accent
            : 'linear-gradient(180deg, #1E2638 0%, #141A28 100%)',
        border: `1px solid ${active > 0.35 ? THEME.accent : THEME.borderStrong}`,
        boxShadow:
          active > 0.35
            ? `0 0 16px rgba(56,189,248,0.45), 0 1px 0 #0EA5E9`
            : '0 3px 0 #070A10',
        transform: `translateY(${pressY}px)`,
      }}
    >
      {label}
    </div>
  );
};

export const HeroSwitch: React.FC = () => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  // Timeline (240 frames @ 30fps = 8.0s seamless loop):
  //   0..36  : Local Linux Desktop (WS 1)
  //  36..52  : Super+Shift+H pressed
  //  46..72  : Instant spring whip to WS 5 (Borderless Windows RDP)
  //  85..112 : Alt+Tab inside Windows (proves keyboard grab works)
  // 136..154 : Ctrl+Alt+Shift+Q pressed (evdev bypasses X11 grab)
  // 148..174 : Instant spring whip back to WS 1 (RDP stays warm on WS 5)
  // 174..240 : Hold local with "WS 5 Warm" badge, clean fade back to loop start

  const goRemote = spring({
    frame: frame - 46,
    fps,
    config: { damping: 18, stiffness: 190, mass: 0.85 },
  });
  const goBack = spring({
    frame: frame - 148,
    fps,
    config: { damping: 18, stiffness: 190, mass: 0.85 },
  });

  // 0 = Linux WS 1, 1 = Windows WS 5
  const slideProgress = clamp01(goRemote - goBack);
  const onRemote = slideProgress > 0.5;

  // Key press envelopes (smooth bell)
  const keyIn =
    frame >= 32 && frame <= 54
      ? Math.sin(clamp01((frame - 32) / 22) * Math.PI)
      : 0;
  const altTabPress =
    frame >= 90 && frame <= 112
      ? Math.sin(clamp01((frame - 90) / 22) * Math.PI)
      : 0;
  const keyOut =
    frame >= 134 && frame <= 156
      ? Math.sin(clamp01((frame - 134) / 22) * Math.PI)
      : 0;

  // Active window inside Windows toggles cleanly on Alt+Tab
  const winFocusSwap = easeInOutCubic(clamp01((frame - 98) / 10));

  // Evdev bypass pill appears right as Ctrl+Alt+Shift+Q fires
  const evdevOpacity =
    frame >= 136 && frame <= 184
      ? clamp01((frame - 136) / 6) * clamp01((184 - frame) / 12)
      : 0;

  // Warm badge appears after returning from WS 5 and fades out cleanly before frame 240
  const warmBadgeOpacity =
    frame >= 166 && frame <= 232
      ? clamp01((frame - 166) / 10) * clamp01((232 - frame) / 12)
      : 0;

  // Latency flash badge right after each switch
  const switchInBadge =
    frame >= 52 && frame <= 108
      ? clamp01((frame - 52) / 6) * clamp01((108 - frame) / 12)
      : 0;
  const switchOutBadge =
    frame >= 154 && frame <= 206
      ? clamp01((frame - 154) / 6) * clamp01((206 - frame) / 12)
      : 0;

  const viewportW = 840;
  const viewportH = 326;
  const trackX = -slideProgress * viewportW;

  return (
    <AbsoluteFill
      style={{
        backgroundColor: THEME.bg,
        backgroundImage: `radial-gradient(${THEME.bgGrid} 1px, transparent 1px)`,
        backgroundSize: '24px 24px',
        fontFamily: THEME.fontSans,
        color: THEME.text,
        padding: '24px 60px',
        display: 'flex',
        flexDirection: 'column',
        justifyContent: 'space-between',
      }}
    >
      {/* Top header row: Brand + Workspace Indicator */}
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
          <div
            style={{
              width: 10,
              height: 10,
              borderRadius: 99,
              background: onRemote ? THEME.accent : THEME.green,
              boxShadow: `0 0 12px ${onRemote ? THEME.accent : THEME.green}`,
            }}
          />
          <span style={{ fontSize: 15, fontWeight: 700, letterSpacing: '-0.01em' }}>
            WarpDesk
          </span>
          <span
            style={{
              fontSize: 12,
              color: THEME.textMuted,
              fontFamily: THEME.fontMono,
              padding: '2px 8px',
              borderRadius: 6,
              background: THEME.surface,
              border: `1px solid ${THEME.border}`,
            }}
          >
            {onRemote ? 'Workspace 5 · Windows RDP (Borderless)' : 'Workspace 1 · Linux Desktop'}
          </span>
        </div>

        {/* Workspace strip */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
          {[1, 2, 3, 4, 5].map((ws) => {
            const active = onRemote ? ws === 5 : ws === 1;
            const isRemoteSlot = ws === 5;
            return (
              <div
                key={ws}
                style={{
                  width: isRemoteSlot ? 54 : 26,
                  height: 24,
                  borderRadius: 6,
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  fontFamily: THEME.fontMono,
                  fontSize: 11,
                  fontWeight: 700,
                  background: active
                    ? isRemoteSlot
                      ? THEME.accentSoft
                      : THEME.greenSoft
                    : THEME.surface,
                  color: active
                    ? isRemoteSlot
                      ? THEME.accent
                      : THEME.green
                    : THEME.textDim,
                  border: `1px solid ${
                    active
                      ? isRemoteSlot
                        ? THEME.accentBorder
                        : THEME.greenBorder
                      : THEME.border
                  }`,
                }}
              >
                {isRemoteSlot ? '5·RDP' : ws}
              </div>
            );
          })}
        </div>
      </div>

      {/* Center Display Viewport (sliding between WS 1 Linux and WS 5 Windows) */}
      <div
        style={{
          position: 'relative',
          width: viewportW,
          height: viewportH,
          borderRadius: 14,
          overflow: 'hidden',
          border: `1px solid ${onRemote ? THEME.accentBorder : THEME.borderStrong}`,
          boxShadow: '0 22px 50px rgba(0,0,0,0.55)',
          background: '#0D1119',
        }}
      >
        <div
          style={{
            display: 'flex',
            width: viewportW * 2,
            height: viewportH,
            transform: `translateX(${trackX}px)`,
          }}
        >
          {/* SLIDE 1: LINUX WORKSPACE 1 */}
          <div
            style={{
              width: viewportW,
              height: viewportH,
              position: 'relative',
              background:
                'linear-gradient(145deg, #0D1320 0%, #0A0E17 65%, #0F172A 100%)',
              padding: 18,
              boxSizing: 'border-box',
              display: 'flex',
              gap: 14,
            }}
          >
            {/* Mock Linux Terminal */}
            <div
              style={{
                flex: 1.15,
                height: 252,
                borderRadius: 10,
                background: '#0B0F17',
                border: `1px solid ${THEME.border}`,
                overflow: 'hidden',
                display: 'flex',
                flexDirection: 'column',
              }}
            >
              <div
                style={{
                  height: 28,
                  padding: '0 12px',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  background: '#121826',
                  borderBottom: `1px solid ${THEME.border}`,
                }}
              >
                <div style={{ display: 'flex', gap: 6 }}>
                  <div style={{ width: 8, height: 8, borderRadius: 99, background: '#EF4444' }} />
                  <div style={{ width: 8, height: 8, borderRadius: 99, background: '#F59E0B' }} />
                  <div style={{ width: 8, height: 8, borderRadius: 99, background: '#10B981' }} />
                </div>
                <span style={{ fontFamily: THEME.fontMono, fontSize: 11, color: THEME.textMuted }}>
                  linux-laptop — bash
                </span>
                <div style={{ width: 24 }} />
              </div>
              <div
                style={{
                  padding: '14px 16px',
                  fontFamily: THEME.fontMono,
                  fontSize: 12,
                  lineHeight: 1.75,
                  color: THEME.textMuted,
                }}
              >
                <div>
                  <span style={{ color: THEME.green }}>➜</span>{' '}
                  <span style={{ color: THEME.text }}>warpdesk netcheck</span>
                </div>
                <div style={{ color: THEME.accent }}>
                  ok workstation recommended=smooth
                </div>
                <div style={{ color: THEME.textDim }}>
                  Wi-Fi -56 dBm (867 Mbps) · 3 ms direct
                </div>
                <div style={{ marginTop: 10 }}>
                  <span style={{ color: THEME.green }}>➜</span>{' '}
                  <span style={{ color: THEME.text }}>warpdesk status</span>
                </div>
                <div style={{ color: THEME.green }}>
                  workstation=live(smooth) · ws=5
                </div>
              </div>
            </div>

            {/* Mock Linux Browser / Notes Card */}
            <div
              style={{
                flex: 0.85,
                height: 252,
                borderRadius: 10,
                background: '#111623',
                border: `1px solid ${THEME.border}`,
                padding: 16,
                boxSizing: 'border-box',
                display: 'flex',
                flexDirection: 'column',
                justifyContent: 'space-between',
              }}
            >
              <div>
                <div
                  style={{
                    fontSize: 11,
                    fontFamily: THEME.fontMono,
                    color: THEME.green,
                    marginBottom: 8,
                  }}
                >
                  LOCAL WORKSPACE 1
                </div>
                <div style={{ fontSize: 16, fontWeight: 700, marginBottom: 8 }}>
                  Native Linux Apps
                </div>
                <div style={{ fontSize: 12.5, color: THEME.textMuted, lineHeight: 1.55 }}>
                  Local browser, editors, and terminals stay untouched on Workspaces 1–4.
                </div>
              </div>
              <div
                style={{
                  opacity: warmBadgeOpacity,
                  transform: `translateY(${(1 - warmBadgeOpacity) * 6}px)`,
                  padding: '8px 10px',
                  borderRadius: 8,
                  background: THEME.accentSoft,
                  border: `1px solid ${THEME.accentBorder}`,
                  fontFamily: THEME.fontMono,
                  fontSize: 11,
                  color: THEME.accent,
                }}
              >
                ● WS 5 RDP session warm — next switch &lt;10ms
              </div>
            </div>

            {/* Bottom Linux Panel */}
            <div
              style={{
                position: 'absolute',
                left: 0,
                right: 0,
                bottom: 0,
                height: 30,
                background: '#080B11',
                borderTop: `1px solid ${THEME.border}`,
                padding: '0 14px',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                fontFamily: THEME.fontMono,
                fontSize: 11,
                color: THEME.textDim,
              }}
            >
              <span>Linux X11 (Cinnamon / GNOME / i3)</span>
              <span style={{ color: THEME.green }}>power: balanced</span>
            </div>
          </div>

          {/* SLIDE 2: WINDOWS WORKSPACE 5 (TRUE BORDERLESS FULLSCREEN RDP) */}
          <div
            style={{
              width: viewportW,
              height: viewportH,
              position: 'relative',
              background:
                'linear-gradient(135deg, #0D1B2E 0%, #0A1424 50%, #091829 100%)',
              padding: 18,
              boxSizing: 'border-box',
              display: 'flex',
              gap: 14,
            }}
          >
            {/* Windows App 1: IDE */}
            <div
              style={{
                flex: 1.15,
                height: 252,
                borderRadius: 10,
                background: '#111927',
                border: `1px solid ${
                  winFocusSwap < 0.5 ? THEME.accentBorder : THEME.border
                }`,
                boxShadow:
                  winFocusSwap < 0.5 ? '0 0 24px rgba(56,189,248,0.14)' : 'none',
                padding: 14,
                boxSizing: 'border-box',
                display: 'flex',
                flexDirection: 'column',
                gap: 8,
              }}
            >
              <div
                style={{
                  fontFamily: THEME.fontMono,
                  fontSize: 11,
                  color: winFocusSwap < 0.5 ? THEME.accent : THEME.textDim,
                }}
              >
                Windows 11 Pro · VS Code / Desktop App
              </div>
              <div
                style={{
                  fontFamily: THEME.fontMono,
                  fontSize: 11.5,
                  color: THEME.textMuted,
                  lineHeight: 1.7,
                  marginTop: 4,
                }}
              >
                <div>
                  <span style={{ color: '#60A5FA' }}>fn</span>{' '}
                  <span style={{ color: THEME.text }}>switch_desktop</span>() {'{'}
                </div>
                <div style={{ paddingLeft: 16 }}>
                  <span style={{ color: THEME.green }}>// Hardware AVC 4:4:4 crisp text</span>
                </div>
                <div style={{ paddingLeft: 16 }}>
                  <span style={{ color: THEME.text }}>gpu_encode</span>(
                  <span style={{ color: THEME.amber }}>60_fps</span>);
                </div>
                <div style={{ paddingLeft: 16 }}>
                  <span style={{ color: THEME.text }}>local_cursor</span>(
                  <span style={{ color: THEME.accent }}>0_ms</span>);
                </div>
                <div>{'}'}</div>
              </div>
            </div>

            {/* Windows App 2: PowerShell / Git */}
            <div
              style={{
                flex: 0.85,
                height: 252,
                borderRadius: 10,
                background: '#0D1522',
                border: `1px solid ${
                  winFocusSwap >= 0.5 ? THEME.accentBorder : THEME.border
                }`,
                boxShadow:
                  winFocusSwap >= 0.5 ? '0 0 24px rgba(56,189,248,0.18)' : 'none',
                padding: 14,
                boxSizing: 'border-box',
                display: 'flex',
                flexDirection: 'column',
                justifyContent: 'space-between',
              }}
            >
              <div>
                <div
                  style={{
                    fontFamily: THEME.fontMono,
                    fontSize: 11,
                    color: winFocusSwap >= 0.5 ? THEME.accent : THEME.textDim,
                    marginBottom: 8,
                  }}
                >
                  PowerShell · Office LAN
                </div>
                <div
                  style={{
                    fontFamily: THEME.fontMono,
                    fontSize: 11.5,
                    color: THEME.textMuted,
                    lineHeight: 1.7,
                  }}
                >
                  <div>PS&gt; git push origin main</div>
                  <div style={{ color: THEME.green }}>Everything up-to-date</div>
                </div>
              </div>
              <div
                style={{
                  fontFamily: THEME.fontMono,
                  fontSize: 11,
                  color: THEME.textMuted,
                  padding: '6px 8px',
                  borderRadius: 6,
                  background: 'rgba(56,189,248,0.08)',
                  border: `1px solid ${THEME.border}`,
                }}
              >
                Alt+Tab &amp; Super work natively inside Windows
              </div>
            </div>

            {/* Windows 11 Taskbar */}
            <div
              style={{
                position: 'absolute',
                left: 0,
                right: 0,
                bottom: 0,
                height: 30,
                background: 'rgba(12, 18, 30, 0.92)',
                borderTop: '1px solid rgba(56, 189, 248, 0.22)',
                padding: '0 14px',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                fontFamily: THEME.fontMono,
                fontSize: 11,
                color: THEME.textMuted,
              }}
            >
              <span style={{ color: THEME.accent }}>⊞ Windows 11 Pro · 1920×1200</span>
              <span style={{ color: THEME.textDim }}>0px borders · 0 toolbars · GFX AVC 4:4:4</span>
              <span style={{ color: THEME.amber }}>power: performance</span>
            </div>
          </div>
        </div>

        {/* Overlay Speed Badges (centered cleanly above bottom panel — zero text overlap) */}
        {switchInBadge > 0.01 && (
          <div
            style={{
              position: 'absolute',
              bottom: 42,
              left: '50%',
              opacity: switchInBadge,
              transform: `translate(-50%, ${(1 - switchInBadge) * 6}px)`,
              padding: '5px 12px',
              borderRadius: 99,
              background: 'rgba(9, 12, 18, 0.92)',
              border: `1px solid ${THEME.accentBorder}`,
              boxShadow: '0 8px 24px rgba(0,0,0,0.55)',
              fontFamily: THEME.fontMono,
              fontSize: 12,
              fontWeight: 700,
              color: THEME.accent,
              whiteSpace: 'nowrap',
            }}
          >
            ⚡ Switched to WS 5 in 6.4 ms
          </div>
        )}
        {switchOutBadge > 0.01 && (
          <div
            style={{
              position: 'absolute',
              bottom: 42,
              left: '50%',
              opacity: switchOutBadge,
              transform: `translate(-50%, ${(1 - switchOutBadge) * 6}px)`,
              padding: '5px 12px',
              borderRadius: 99,
              background: 'rgba(9, 12, 18, 0.92)',
              border: `1px solid ${THEME.greenBorder}`,
              boxShadow: '0 8px 24px rgba(0,0,0,0.55)',
              fontFamily: THEME.fontMono,
              fontSize: 12,
              fontWeight: 700,
              color: THEME.green,
              whiteSpace: 'nowrap',
            }}
          >
            ⚡ Returned to Linux in 5.8 ms
          </div>
        )}
      </div>

      {/* Bottom Keycap Controls Bar */}
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <KeyCap label="Super" active={keyIn} wide />
          <span style={{ color: THEME.textDim }}>+</span>
          <KeyCap label="Shift" active={keyIn} wide />
          <span style={{ color: THEME.textDim }}>+</span>
          <KeyCap label="H" active={keyIn} />
          <span style={{ marginLeft: 6, fontSize: 12.5, color: THEME.textMuted }}>
            Jump to Windows
          </span>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 6, opacity: altTabPress > 0.05 ? 1 : 0.45 }}>
          <KeyCap label="Alt" active={altTabPress} />
          <span style={{ color: THEME.textDim }}>+</span>
          <KeyCap label="Tab" active={altTabPress} />
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 8, position: 'relative' }}>
          {evdevOpacity > 0.01 && (
            <div
              style={{
                position: 'absolute',
                top: -27,
                right: 0,
                opacity: evdevOpacity,
                fontFamily: THEME.fontMono,
                fontSize: 10.5,
                padding: '2px 8px',
                borderRadius: 6,
                background: THEME.surfaceAlt,
                border: `1px solid ${THEME.accentBorder}`,
                color: THEME.accent,
                whiteSpace: 'nowrap',
              }}
            >
              /dev/input evdev · bypasses X11 grab
            </div>
          )}
          <KeyCap label="Ctrl" active={keyOut} />
          <KeyCap label="Alt" active={keyOut} />
          <KeyCap label="Shift" active={keyOut} wide />
          <KeyCap label="Q" active={keyOut} />
          <span style={{ marginLeft: 4, fontSize: 12.5, color: THEME.textMuted }}>
            Back to Linux
          </span>
        </div>
      </div>
    </AbsoluteFill>
  );
};
