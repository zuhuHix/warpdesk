import React from 'react';
import { AbsoluteFill, useCurrentFrame } from 'remotion';
import { THEME, clamp01 } from './theme';

const STAGES = [
  {
    step: '01',
    title: 'Global Input',
    sub: 'evdev (Linux) · LL Hook (Win)',
    items: ['Super/Win+Shift+H -> in', 'Ctrl+Alt+Shift+Q -> back', 'Bypasses fullscreen grab'],
    color: THEME.accent,
  },
  {
    step: '02',
    title: 'Rust Daemon',
    sub: '0 crates · single binary',
    items: ['X11 WS / Win32 focus flip', 'Wi-Fi / Tailscale / RTT probe', 'Native tray + power boost'],
    color: '#60A5FA',
  },
  {
    step: '03',
    title: 'OS Credentials',
    sub: 'Keyring / Credential Mgr',
    items: ['Encrypted at rest (DPAPI)', '0-prompt repeat login', 'Never exposed in argv'],
    color: THEME.amber,
  },
  {
    step: '04',
    title: 'Windows RDP',
    sub: 'FreeRDP 3 / mstsc.exe',
    items: ['0px borderless fullscreen', 'GPU AVC 4:4:4 / Ultra-Light', 'Tailscale & LAN firewall'],
    color: THEME.green,
  },
];

export const Architecture: React.FC = () => {
  const frame = useCurrentFrame();
  const cycle = (frame / 210) * 4;

  return (
    <AbsoluteFill
      style={{
        backgroundColor: THEME.bg,
        backgroundImage: `radial-gradient(${THEME.bgGrid} 1px, transparent 1px)`,
        backgroundSize: '24px 24px',
        fontFamily: THEME.fontSans,
        color: THEME.text,
        padding: '28px 40px',
        display: 'flex',
        flexDirection: 'column',
        justifyContent: 'space-between',
      }}
    >
      {/* Header */}
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
        <div>
          <div
            style={{
              fontFamily: THEME.fontMono,
              fontSize: 11,
              color: THEME.accent,
              letterSpacing: '0.08em',
              textTransform: 'uppercase',
            }}
          >
            Cross-Platform Architecture
          </div>
          <div style={{ fontSize: 18.5, fontWeight: 700, marginTop: 2, whiteSpace: 'nowrap' }}>
            From keypress to borderless Windows
          </div>
        </div>

        <div
          style={{
            fontFamily: THEME.fontMono,
            fontSize: 11,
            color: THEME.textMuted,
            padding: '5px 10px',
            borderRadius: 8,
            background: THEME.surface,
            border: `1px solid ${THEME.border}`,
            whiteSpace: 'nowrap',
          }}
        >
          Linux &amp; Windows ── Tailscale / LAN ── Windows Pro
        </div>
      </div>

      {/* 4 Pipeline Cards */}
      <div
        style={{
          position: 'relative',
          display: 'flex',
          alignItems: 'stretch',
          justifyContent: 'space-between',
          gap: 16,
        }}
      >
        {STAGES.map((stage, i) => {
          const rawDist = Math.abs(((cycle - i + 6) % 4) - 2);
          const dist = Math.abs(2 - rawDist);
          const focus = clamp01(1 - dist * 1.15);

          return (
            <React.Fragment key={stage.step}>
              <div
                style={{
                  flex: 1,
                  height: 244,
                  borderRadius: 14,
                  background: THEME.surface,
                  border: `1px solid ${focus > 0.25 ? stage.color : THEME.border}`,
                  boxShadow:
                    focus > 0.25
                      ? `0 0 ${Math.round(focus * 26)}px rgba(56,189,248,0.22)`
                      : 'none',
                  padding: 16,
                  boxSizing: 'border-box',
                  display: 'flex',
                  flexDirection: 'column',
                  justifyContent: 'space-between',
                  transform: `translateY(${-focus * 4}px)`,
                }}
              >
                <div>
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      marginBottom: 8,
                    }}
                  >
                    <span
                      style={{
                        fontFamily: THEME.fontMono,
                        fontSize: 11,
                        fontWeight: 700,
                        padding: '2px 7px',
                        borderRadius: 5,
                        background: focus > 0.25 ? stage.color : THEME.surfaceAlt,
                        color: focus > 0.25 ? '#090C12' : THEME.textDim,
                      }}
                    >
                      {stage.step}
                    </span>
                    <div
                      style={{
                        width: 7,
                        height: 7,
                        borderRadius: 99,
                        background: stage.color,
                        opacity: 0.35 + focus * 0.65,
                      }}
                    />
                  </div>
                  <div style={{ fontSize: 16, fontWeight: 700 }}>{stage.title}</div>
                  <div
                    style={{
                      fontFamily: THEME.fontMono,
                      fontSize: 10.5,
                      color: stage.color,
                      marginTop: 2,
                    }}
                  >
                    {stage.sub}
                  </div>
                </div>

                <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                  {stage.items.map((item) => (
                    <div
                      key={item}
                      style={{
                        fontSize: 11,
                        fontFamily: THEME.fontMono,
                        color: THEME.textMuted,
                        padding: '5px 7px',
                        borderRadius: 6,
                        background: THEME.surfaceAlt,
                        border: `1px solid ${THEME.border}`,
                      }}
                    >
                      {item}
                    </div>
                  ))}
                </div>
              </div>

              {i < STAGES.length - 1 && (
                <div
                  style={{
                    width: 14,
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    flexShrink: 0,
                  }}
                >
                  <svg width="14" height="24" viewBox="0 0 14 24">
                    <path
                      d="M2 12 H11 M8 8 L12 12 L8 16"
                      fill="none"
                      stroke={focus > 0.2 ? stage.color : THEME.borderStrong}
                      strokeWidth="2"
                      strokeLinecap="round"
                      strokeLinejoin="round"
                    />
                  </svg>
                </div>
              )}
            </React.Fragment>
          );
        })}
      </div>

      {/* Footer */}
      <div
        style={{
          display: 'flex',
          justifyContent: 'space-between',
          fontFamily: THEME.fontMono,
          fontSize: 11.5,
          color: THEME.textDim,
        }}
      >
        <span>Linux → Windows &amp; Windows → Windows · No Electron · Zero background video streams</span>
        <span style={{ color: THEME.green }}>MIT License</span>
      </div>
    </AbsoluteFill>
  );
};
