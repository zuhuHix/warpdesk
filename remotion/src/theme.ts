export const THEME = {
  bg: '#090C12',
  bgGrid: 'rgba(148, 163, 184, 0.06)',
  surface: '#111622',
  surfaceAlt: '#161D2E',
  border: 'rgba(148, 163, 184, 0.16)',
  borderStrong: 'rgba(148, 163, 184, 0.30)',
  text: '#F1F5F9',
  textMuted: '#94A3B8',
  textDim: '#64748B',
  accent: '#38BDF8',
  accentSoft: 'rgba(56, 189, 248, 0.14)',
  accentBorder: 'rgba(56, 189, 248, 0.45)',
  green: '#34D399',
  greenSoft: 'rgba(52, 211, 153, 0.14)',
  greenBorder: 'rgba(52, 211, 153, 0.45)',
  amber: '#FBBF24',
  amberSoft: 'rgba(251, 191, 36, 0.14)',
  amberBorder: 'rgba(251, 191, 36, 0.45)',
  fontSans:
    '-apple-system, BlinkMacSystemFont, "Inter", "Segoe UI", Roboto, sans-serif',
  fontMono:
    '"JetBrains Mono", "Fira Code", ui-monospace, SFMono-Regular, Menlo, monospace',
};

export function clamp01(v: number): number {
  return Math.max(0, Math.min(1, v));
}

export function easeOutCubic(t: number): number {
  const x = clamp01(t);
  return 1 - Math.pow(1 - x, 3);
}

export function easeInOutCubic(t: number): number {
  const x = clamp01(t);
  return x < 0.5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2;
}
