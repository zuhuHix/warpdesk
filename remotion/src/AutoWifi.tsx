import React from 'react';
import { AbsoluteFill, interpolate, useCurrentFrame } from 'remotion';
import { THEME, clamp01, easeInOutCubic } from './theme';

export const AutoWifi: React.FC = () => {
  const frame = useCurrentFrame();

  // Timeline (240 frames @ 30fps = 8.0s seamless loop):
  //   0..96  : Strong Wi-Fi / Direct Tailscale -> Smooth (AVC 4:4:4)
  //  96..118 : Smooth transition to Rough Wi-Fi / Relay
  // 118..214 : Bad Wi-Fi / Hotspot -> Ultra-Light (RFX Progressive)
  // 214..240 : Smooth transition back to Strong Wi-Fi for seamless loop

  const toBad = easeInOutCubic(clamp01((frame - 96) / 22));
  const backGood = easeInOutCubic(clamp01((frame - 216) / 20));
  const badMix = clamp01(toBad - backGood);
  const isBad = badMix > 0.5;

  const dbm = Math.round(interpolate(badMix, [0, 1], [-56, -79]));
  const mbps = Math.round(interpolate(badMix, [0, 1], [867, 42]));
  const rtt = Math.round(interpolate(badMix, [0, 1], [3, 64]));
  const jitter = Math.round(interpolate(badMix, [0, 1], [1, 22]));

  const accentColor = isBad ? THEME.amber : THEME.green;
  const accentSoft = isBad ? THEME.amberSoft : THEME.greenSoft;
  const accentBorder = isBad ? THEME.amberBorder : THEME.greenBorder;

  // Animated traveling data pulses along center connectors (continuous periodic phase)
  const pulse1 = (frame / 32) % 1;
  const pulse2 = ((frame + 16) / 32) % 1;

  // Active Wi-Fi bars (4 bars when strong, 1-2 bars when weak)
  const activeBars = badMix < 0.35 ? 4 : badMix < 0.65 ? 2 : 1;

  return (
    <AbsoluteFill
      style={{
        backgroundColor: THEME.bg,
        backgroundImage: `radial-gradient(${THEME.bgGrid} 1px, transparent 1px)`,
        backgroundSize: '24px 24px',
        fontFamily: THEME.fontSans,
        color: THEME.text,
        padding: '26px 46px',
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
            Auto Network Quality Detection (~250 ms)
          </div>
          <div style={{ fontSize: 20, fontWeight: 700, marginTop: 2 }}>
            Adapts FreeRDP before every connect
          </div>
        </div>

        <div
          style={{
            padding: '6px 12px',
            borderRadius: 99,
            fontFamily: THEME.fontMono,
            fontSize: 12,
            fontWeight: 700,
            background: accentSoft,
            border: `1px solid ${accentBorder}`,
            color: accentColor,
          }}
        >
          {isBad ? '● ROUGH WI-FI DETECTED' : '● FAST LINK DETECTED'}
        </div>
      </div>

      {/* Main 3-column flow */}
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 12,
        }}
      >
        {/* LEFT CARD: Live Network Telemetry */}
        <div
          style={{
            width: 318,
            height: 258,
            borderRadius: 14,
            background: THEME.surface,
            border: `1px solid ${accentBorder}`,
            padding: 20,
            boxSizing: 'border-box',
            display: 'flex',
            flexDirection: 'column',
            justifyContent: 'space-between',
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
            <span style={{ fontFamily: THEME.fontMono, fontSize: 11.5, color: THEME.textMuted }}>
              LIVE PROBE (iw + nmcli + ping)
            </span>
            {/* Signal Bars */}
            <div style={{ display: 'flex', alignItems: 'flex-end', gap: 3, height: 18 }}>
              {[1, 2, 3, 4].map((bar) => (
                <div
                  key={bar}
                  style={{
                    width: 4,
                    height: 4 + bar * 3.5,
                    borderRadius: 2,
                    background: bar <= activeBars ? accentColor : 'rgba(148,163,184,0.2)',
                  }}
                />
              ))}
            </div>
          </div>

          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12 }}>
            <div
              style={{
                padding: '10px 12px',
                borderRadius: 9,
                background: THEME.surfaceAlt,
                border: `1px solid ${THEME.border}`,
              }}
            >
              <div style={{ fontSize: 10.5, color: THEME.textDim, fontFamily: THEME.fontMono }}>
                WI-FI SIGNAL
              </div>
              <div
                style={{
                  fontSize: 20,
                  fontWeight: 700,
                  fontFamily: THEME.fontMono,
                  color: accentColor,
                  marginTop: 2,
                }}
              >
                {dbm} dBm
              </div>
            </div>

            <div
              style={{
                padding: '10px 12px',
                borderRadius: 9,
                background: THEME.surfaceAlt,
                border: `1px solid ${THEME.border}`,
              }}
            >
              <div style={{ fontSize: 10.5, color: THEME.textDim, fontFamily: THEME.fontMono }}>
                LINK RATE
              </div>
              <div
                style={{
                  fontSize: 20,
                  fontWeight: 700,
                  fontFamily: THEME.fontMono,
                  color: THEME.text,
                  marginTop: 2,
                }}
              >
                {mbps} <span style={{ fontSize: 12, color: THEME.textMuted }}>Mbps</span>
              </div>
            </div>

            <div
              style={{
                padding: '10px 12px',
                borderRadius: 9,
                background: THEME.surfaceAlt,
                border: `1px solid ${THEME.border}`,
              }}
            >
              <div style={{ fontSize: 10.5, color: THEME.textDim, fontFamily: THEME.fontMono }}>
                PING RTT / JITTER
              </div>
              <div
                style={{
                  fontSize: 17,
                  fontWeight: 700,
                  fontFamily: THEME.fontMono,
                  color: accentColor,
                  marginTop: 4,
                }}
              >
                {rtt} ms <span style={{ fontSize: 11, color: THEME.textMuted }}>±{jitter}</span>
              </div>
            </div>

            <div
              style={{
                padding: '10px 12px',
                borderRadius: 9,
                background: THEME.surfaceAlt,
                border: `1px solid ${THEME.border}`,
              }}
            >
              <div style={{ fontSize: 10.5, color: THEME.textDim, fontFamily: THEME.fontMono }}>
                TAILSCALE PATH
              </div>
              <div
                style={{
                  fontSize: 15,
                  fontWeight: 700,
                  fontFamily: THEME.fontMono,
                  color: isBad ? THEME.amber : THEME.accent,
                  marginTop: 5,
                }}
              >
                {isBad ? 'DERP RELAY' : 'DIRECT UDP'}
              </div>
            </div>
          </div>

          <div
            style={{
              fontFamily: THEME.fontMono,
              fontSize: 11,
              color: THEME.textMuted,
              display: 'flex',
              justifyContent: 'space-between',
            }}
          >
            <span>Metered / Hotspot:</span>
            <span style={{ color: isBad ? THEME.amber : THEME.green, fontWeight: 700 }}>
              {isBad ? 'YES' : 'NO'}
            </span>
          </div>
        </div>

        {/* CENTER: Animated SVG Connectors + Decision Engine */}
        <div
          style={{
            width: 196,
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            gap: 10,
          }}
        >
          <svg width="196" height="90" viewBox="0 0 196 90">
            <line
              x1="6"
              y1="45"
              x2="190"
              y2="45"
              stroke={THEME.borderStrong}
              strokeWidth="2"
              strokeDasharray="4 4"
            />
            <circle cx={6 + pulse1 * 184} cy="45" r="4.5" fill={accentColor} />
            <circle cx={6 + pulse2 * 184} cy="45" r="3.5" fill={THEME.accent} opacity="0.7" />
            <rect
              x="44"
              y="16"
              width="108"
              height="58"
              rx="12"
              fill={THEME.surfaceAlt}
              stroke={THEME.accentBorder}
              strokeWidth="1.5"
            />
            <text
              x="98"
              y="41"
              textAnchor="middle"
              fill={THEME.text}
              fontSize="12.5"
              fontWeight="700"
              fontFamily={THEME.fontSans}
            >
              WarpDesk
            </text>
            <text
              x="98"
              y="58"
              textAnchor="middle"
              fill={THEME.accent}
              fontSize="10.5"
              fontFamily={THEME.fontMono}
            >
              rdp_mode=auto
            </text>
          </svg>
          <div
            style={{
              fontFamily: THEME.fontMono,
              fontSize: 10.5,
              color: THEME.textDim,
              textAlign: 'center',
              lineHeight: 1.5,
            }}
          >
            Slow if &lt;-72 dBm, &lt;80 Mbps,
            <br />
            relay, metered, or &gt;45 ms RTT
          </div>
        </div>

        {/* RIGHT CARD: Selected FreeRDP Profile */}
        <div
          style={{
            width: 332,
            height: 258,
            borderRadius: 14,
            background: THEME.surface,
            border: `1px solid ${accentBorder}`,
            boxShadow: `0 0 32px ${isBad ? 'rgba(251,191,36,0.10)' : 'rgba(52,211,153,0.10)'}`,
            padding: 20,
            boxSizing: 'border-box',
            display: 'flex',
            flexDirection: 'column',
            justifyContent: 'space-between',
          }}
        >
          <div>
            <div style={{ fontFamily: THEME.fontMono, fontSize: 11, color: accentColor }}>
              SELECTED FREERDP PROFILE
            </div>
            <div style={{ fontSize: 21, fontWeight: 700, marginTop: 4 }}>
              {isBad ? 'Bad Wi-Fi · Ultra-Light' : 'Smooth · AVC 4:4:4'}
            </div>
          </div>

          <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
            {(isBad
              ? [
                  ['Codec', 'GFX RFX Progressive + Bitmap Cache'],
                  ['Network', 'broadband-low · Compression L2'],
                  ['Bandwidth', '~0.3 – 1.5 Mbps · Crisp Text'],
                  ['Extras', 'Wallpaper/Anims/Audio Off · 0ms Cursor'],
                ]
              : [
                  ['Codec', 'Hardware GPU AVC 4:4:4 (32-bit)'],
                  ['Network', 'UDP + TCP Multitransport (/network:auto)'],
                  ['Framerate', 'Adaptive up to 60 FPS + ClearType'],
                  ['Extras', 'PulseAudio + Clipboard + 0ms Cursor'],
                ]
            ).map(([k, v]) => (
              <div
                key={k}
                style={{
                  display: 'flex',
                  justifyContent: 'space-between',
                  alignItems: 'center',
                  fontSize: 12,
                  padding: '6px 9px',
                  borderRadius: 7,
                  background: THEME.surfaceAlt,
                  border: `1px solid ${THEME.border}`,
                }}
              >
                <span style={{ color: THEME.textDim, fontFamily: THEME.fontMono, fontSize: 11 }}>
                  {k}
                </span>
                <span style={{ color: THEME.text, fontWeight: 500, fontSize: 11.5 }}>{v}</span>
              </div>
            ))}
          </div>
        </div>
      </div>

      {/* Footer note */}
      <div
        style={{
          display: 'flex',
          justifyContent: 'space-between',
          fontFamily: THEME.fontMono,
          fontSize: 11.5,
          color: THEME.textDim,
        }}
      >
        <span>Override anytime from tray or CLI: warpdesk reconnect &lt;target&gt; [auto|smooth|low]</span>
        <span style={{ color: THEME.accent }}>Zero open apps lost on switch</span>
      </div>
    </AbsoluteFill>
  );
};
