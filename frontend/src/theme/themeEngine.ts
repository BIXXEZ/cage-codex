import type { ThemeConfig } from '../types';

export function resolveThemeFamily(cfg: ThemeConfig): string {
  if (cfg.family) return cfg.family;
  if (cfg.id.startsWith('xp')) return 'xp';
  if (cfg.id.startsWith('pure')) return 'pure';
  if (cfg.id.startsWith('blacksite')) return 'blacksite';
  if (cfg.id.startsWith('neon')) return 'neon';
  return cfg.shape.windowStyle;
}

export function adaptThemePaletteForMode(cfg: ThemeConfig, mode: 'dark' | 'light'): ThemeConfig {
  if (cfg.mode === mode) return cfg;
  const isDark = mode === 'dark';
  return {
    ...cfg,
    mode,
    palette: {
      ...cfg.palette,
      bg: isDark ? '#0b0e14' : '#f4f6f9',
      surface: isDark ? '#141923' : '#ffffff',
      surfaceAlt: isDark ? '#1c2331' : '#e9eef5',
      text: isDark ? '#e6edf6' : '#111827',
      muted: isDark ? '#8b9ab0' : '#5f6b7a',
      border: isDark ? '#2b3547' : '#d2dae4',
    },
  };
}

export function applyThemeToDocument(
  cfg: ThemeConfig,
  opts: { lowPerformance: boolean; reducedMotion: boolean },
) {
  const root = document.documentElement;
  const p = cfg.palette;

  root.dataset.theme = resolveThemeFamily(cfg);

  root.dataset.mode = cfg.mode;
  root.dataset.windowStyle = cfg.shape.windowStyle;
  root.dataset.buttonShape = cfg.shape.buttonShape;
  root.dataset.density = cfg.shape.density;
  root.dataset.texture = opts.lowPerformance || !cfg.effects.decorationsEnabled ? 'none' : cfg.effects.texture;
  root.dataset.decor = cfg.effects.decorationsEnabled && !opts.lowPerformance ? 'on' : 'off';
  root.dataset.perf = opts.lowPerformance ? 'low' : 'normal';
  root.dataset.motion = opts.reducedMotion ? 'reduced' : 'normal';

  const glow = opts.lowPerformance ? 0 : Math.max(0, Math.min(100, cfg.effects.glowIntensity));
  const blur = opts.lowPerformance ? 0 : Math.max(0, Math.min(24, cfg.effects.blurPx));
  const opacity = Math.max(0.55, Math.min(1, (cfg.effects.panelOpacity ?? 95) / 100));

  root.style.setProperty('--bg', p.bg);
  root.style.setProperty('--surface', hexWithAlpha(p.surface, opacity));
  root.style.setProperty('--surface-solid', p.surface);
  root.style.setProperty('--surface-alt', p.surfaceAlt);
  root.style.setProperty('--text', p.text);
  root.style.setProperty('--muted', p.muted);
  root.style.setProperty('--border', p.border);
  root.style.setProperty('--primary', p.primary);
  root.style.setProperty('--secondary', p.secondary);
  root.style.setProperty('--accent', p.accent);
  root.style.setProperty('--warning', p.warning);
  root.style.setProperty('--danger', p.danger);

  root.style.setProperty('--font-sans', cfg.typography.fontFamily);
  root.style.setProperty('--font-mono', cfg.typography.monoFamily);
  root.style.setProperty('--base-size', `${Math.max(11, Math.min(16, cfg.typography.baseSizePx))}px`);

  root.style.setProperty('--radius', `${Math.max(0, Math.min(32, cfg.shape.radiusPx))}px`);
  root.style.setProperty('--border-w', `${Math.max(1, Math.min(3, cfg.shape.borderWidthPx))}px`);
  root.style.setProperty('--glow-px', `${(glow / 100) * 18}px`);
  root.style.setProperty('--glow-alpha', `${(glow / 100) * 0.42}`);
  root.style.setProperty('--blur-px', `${blur}px`);
  root.style.setProperty('--bg-fx', `${(cfg.effects.backgroundEffect ?? 50) / 100}`);

  const densityPad =
    cfg.shape.density === 'compact' ? '10px' : cfg.shape.density === 'spacious' ? '20px' : '14px';
  root.style.setProperty('--card-pad', densityPad);

  if (cfg.bgImage && /^data:image\/(png|jpeg|webp|gif|apng);/i.test(cfg.bgImage)) {
    root.style.setProperty('--bg-image', `url("${cfg.bgImage}")`);
  } else {
    root.style.setProperty('--bg-image', 'none');
  }
}

function hexWithAlpha(hex: string, alpha: number): string {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return hex;
  const n = parseInt(m[1], 16);
  const r = (n >> 16) & 255;
  const g = (n >> 8) & 255;
  const b = n & 255;
  return `rgba(${r}, ${g}, ${b}, ${alpha.toFixed(2)})`;
}

export function playUiSound(kind: 'click' | 'switch' | 'error' | 'success', enabled: boolean) {
  if (!enabled || typeof window === 'undefined') return;
  try {
    const AudioCtx = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
    if (!AudioCtx) return;
    const ctx = new AudioCtx();
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.connect(gain);
    gain.connect(ctx.destination);
    const now = ctx.currentTime;
    if (kind === 'click') {
      osc.type = 'triangle';
      osc.frequency.setValueAtTime(680, now);
      gain.gain.setValueAtTime(0.04, now);
      gain.gain.exponentialRampToValueAtTime(0.001, now + 0.05);
      osc.start(now);
      osc.stop(now + 0.055);
    } else if (kind === 'switch') {
      osc.type = 'sine';
      osc.frequency.setValueAtTime(520, now);
      osc.frequency.exponentialRampToValueAtTime(880, now + 0.09);
      gain.gain.setValueAtTime(0.05, now);
      gain.gain.exponentialRampToValueAtTime(0.001, now + 0.11);
      osc.start(now);
      osc.stop(now + 0.12);
    } else if (kind === 'success') {
      osc.type = 'sine';
      osc.frequency.setValueAtTime(587, now);
      osc.frequency.setValueAtTime(880, now + 0.07);
      gain.gain.setValueAtTime(0.05, now);
      gain.gain.exponentialRampToValueAtTime(0.001, now + 0.18);
      osc.start(now);
      osc.stop(now + 0.19);
    } else {
      osc.type = 'sawtooth';
      osc.frequency.setValueAtTime(240, now);
      osc.frequency.linearRampToValueAtTime(160, now + 0.14);
      gain.gain.setValueAtTime(0.04, now);
      gain.gain.exponentialRampToValueAtTime(0.001, now + 0.16);
      osc.start(now);
      osc.stop(now + 0.17);
    }
    setTimeout(() => void ctx.close(), 300);
  } catch {
    // Ignore AudioContext restriction errors
  }
}
