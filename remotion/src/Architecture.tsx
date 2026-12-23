import React from 'react';
import { AbsoluteFill, useCurrentFrame } from 'remotion';
import { THEME, clamp01 } from './theme';

const STAGES = [
  {
    step: '01',
    title: 'Global Input',
    sub: 'DE + /dev/input evdev',
    items: ['Super+Shift+H -> focus', 'Ctrl+Alt+Shift+Q -> local', 'Bypasses X11 RDP grab'],
    color: THEME.accent,
  },
  {
    step: '02',
    title: 'Rust Daemon',
    sub: '0 crates · ~500 KB',
    items: ['EWMH X11 workspace flip', 'Wi-Fi / Tailscale / RTT probe', 'Auto performance profile'],
    color: '#60A5FA',
  },
  {
    step: '03',
    title: 'OS Keyring',
    sub: 'secret-tool + stdin pipe',
    items: ['1-time zenity prompt', 'Never exposed in ps/argv', 'Auto-clears bad password'],
    color: THEME.amber,
  },
  {
    step: '04',
    title: 'Windows RDP',
    sub: 'FreeRDP 3 -> TermService',
    items: ['+f -decorations on WS 5', 'GPU AVC 4:4:4 / Ultra-Light', 'Tailscale & LAN firewall'],
    color: THEME.green,
  },
];

export const Architecture: React.FC = () => {
  const frame = useCurrentFrame();
  // 210 frames @ 30fps = 7.0s seamless loop: wave sweeps cleanly across 4 nodes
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
            Architecture Overview
          </div>
          <div style={{ fontSize: 20, fontWeight: 700, marginTop: 2 }}>
            From keypress to borderless Windows in one pipeline
          </div>
        </div>

        <div
          style={{
            fontFamily: THEME.fontMono,
            fontSize: 11.5,
            color: THEME.textMuted,
            padding: '5px 10px',
            borderRadius: 8,
            background: THEME.surface,
            border: `1px solid ${THEME.border}`,
          }}
        >
          Linux X11 ── Tailscale / LAN ── Windows 10/11 Pro
        </div>
      </div>

      {/* 4 Pipeline Cards with animated connectors */}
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
          // Circular distance to active sweep position for seamless looping highlight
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
                  border: `1px solid ${
                    focus > 0.25 ? stage.color : THEME.border
                  }`,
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
                        background:
                          focus > 0.25 ? stage.color : THEME.surfaceAlt,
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
        <span>No Electron · No background video streams when idle · Works with native or Flatpak FreeRDP</span>
        <span style={{ color: THEME.green }}>MIT License</span>
      </div>
    </AbsoluteFill>
  );
};
