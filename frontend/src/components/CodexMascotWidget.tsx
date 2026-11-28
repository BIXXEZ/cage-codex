import React, { useEffect, useMemo, useRef, useState } from 'react';
import { ThemedPanel } from './ThemedPanel';
import { useT } from '../i18n/translations';
import { CageMascotElement, registerCageMascotElement } from '../mascot/cageMascotElement';
import { useCageStore } from '../store/useCageStore';
import type { MascotMode } from '../types';

registerCageMascotElement();

export const CodexMascotWidget: React.FC<{ previewState?: MascotMode }> = ({ previewState }) => {
  const t = useT();
  const overview = useCageStore((s) => s.overview);
  const telemetry = useCageStore((s) => s.telemetry);
  const uiSettings = useCageStore((s) => s.uiSettings);
  const windowHidden = useCageStore((s) => s.windowHidden);
  const mascotOverride = useCageStore((s) => s.mascotOverride);
  const setMascotOverride = useCageStore((s) => s.setMascotOverride);
  const activeTheme = useCageStore((s) => s.getActiveThemeConfig());

  const elRef = useRef<CageMascotElement | null>(null);
  const [liveMode, setLiveMode] = useState<MascotMode>('idle');

  const computedMode: MascotMode = useMemo(() => {
    if (previewState) return previewState;
    if (mascotOverride) return mascotOverride;
    const sc = overview?.scheduler;
    if (!sc || sc.total_bindings === 0) return 'sleep';
    if (sc.ready_count === 0 && sc.active_count === 0) {
      if (sc.error_count > 0 || sc.auth_required_count > 0) return 'error';
      if (sc.rate_limited_count > 0 || sc.cooldown_count > 0) return 'sleep';
      return 'offline';
    }
    if ((telemetry?.active_requests ?? 0) > 1 || sc.active_count > 1) return 'busy';
    if ((telemetry?.active_requests ?? 0) > 0 || sc.active_count > 0) return 'working';
    if (sc.error_count > 0) return 'error';
    return 'idle';
  }, [overview, telemetry, previewState, mascotOverride]);

  useEffect(() => {
    const el = elRef.current;
    if (!el || !activeTheme) return;
    const m = activeTheme.mascot;
    el.configure({
      ...m,
      transparent: true,
      auto: uiSettings.mascot_frequency > 0 && !uiSettings.low_performance,
      energy: uiSettings.mascot_frequency,
      speed: uiSettings.low_performance ? 50 : 100,
      glow: uiSettings.low_performance ? 0 : m.glow,
      texture: uiSettings.low_performance ? false : m.texture,
      paused: windowHidden,
      reducedMotion: uiSettings.reduced_motion || uiSettings.low_performance,
      lang: uiSettings.language || 'ru',
    });
  }, [activeTheme, uiSettings, windowHidden]);

  useEffect(() => {
    const el = elRef.current;
    if (!el) return;
    el.play(computedMode);
    setLiveMode(computedMode);
  }, [computedMode]);

  useEffect(() => {
    const el = elRef.current;
    if (!el) return;
    const handler = (e: Event) => {
      const det = (e as CustomEvent<{ state: MascotMode }>).detail;
      if (det?.state) setLiveMode(det.state);
    };
    el.addEventListener('mascot-state', handler);
    return () => el.removeEventListener('mascot-state', handler);
  }, []);

  if (!uiSettings.mascot_enabled && !previewState) return null;

  const customMedia = activeTheme?.mascotMediaUrl;
  const quote = t.mascot.quotes[liveMode] || t.mascot.quotes.idle;

  return (
    <ThemedPanel title={t.mascot.title} right={<span style={{ fontSize: 10, opacity: 0.7 }}>{liveMode.toUpperCase()}</span>}>
      <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 6, height: '100%' }}>
        <div
          style={{
            fontSize: 11,
            padding: '4px 10px',
            borderRadius: 'var(--radius)',
            border: '1px solid var(--border)',
            background: 'var(--surface-alt)',
            color: 'var(--text)',
            maxWidth: '100%',
            textAlign: 'center',
          }}
        >
          «{quote}»
        </div>

        <div style={{ width: '100%', height: 215, position: 'relative' }}>
          {customMedia ? (
            <img
              src={customMedia}
              alt={t.mascot.customAlt}
              style={{ width: '100%', height: '100%', objectFit: 'contain', borderRadius: 'var(--radius)' }}
            />
          ) : (
            // @ts-expect-error custom web component
            <cage-mascot ref={elRef} style={{ width: '100%', height: '100%' }} />
          )}
        </div>

        <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', justifyContent: 'center' }}>
          {(['idle', 'working', 'escape', 'sleep', 'happy'] as MascotMode[]).map((st) => (
            <button
              key={st}
              className={`btn ${liveMode === st ? 'primary' : ''}`}
              style={{ padding: '3px 7px', fontSize: 10 }}
              onClick={() => {
                setMascotOverride(st);
                setTimeout(() => setMascotOverride(null), 4000);
              }}
            >
              {t.mascot.modes[st] || st}
            </button>
          ))}
        </div>
      </div>
    </ThemedPanel>
  );
};
