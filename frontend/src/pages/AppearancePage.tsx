import React, { useEffect, useRef, useState } from 'react';
import { CopyPlus, Download, Moon, Plus, RotateCcw, Save, Sun, Trash2, Upload } from 'lucide-react';
import { api } from '../api';
import { CodexMascotWidget } from '../components/CodexMascotWidget';
import { ThemedPanel } from '../components/ThemedPanel';
import { useT } from '../i18n/translations';
import { useCageStore } from '../store/useCageStore';
import { adaptThemePaletteForMode, resolveThemeFamily } from '../theme/themeEngine';
import type { MascotMode, ThemeConfig } from '../types';

const FONTS = [
  "'Inter', system-ui, -apple-system, sans-serif",
  "'Space Grotesk', 'Inter', sans-serif",
  "'JetBrains Mono', ui-monospace, monospace",
  "'Tahoma', 'Segoe UI', sans-serif",
  "'SF Pro Display', -apple-system, sans-serif",
];

function readSafeImageFile(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    if (file.size > 5 * 1024 * 1024) {
      reject(new Error('Image exceeds 5 MB limit'));
      return;
    }
    const allowed = ['image/png', 'image/jpeg', 'image/webp', 'image/gif', 'image/apng'];
    if (!allowed.includes(file.type)) {
      reject(new Error('Allowed image formats: PNG, JPEG, WebP, GIF, APNG'));
      return;
    }
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result || ''));
    reader.onerror = () => reject(new Error('Failed to read image file'));
    reader.readAsDataURL(file);
  });
}

export const AppearancePage: React.FC = () => {
  const t = useT();
  const themes = useCageStore((s) => s.themes);
  const uiSettings = useCageStore((s) => s.uiSettings);
  const switchTheme = useCageStore((s) => s.switchTheme);
  const toggleThemeMode = useCageStore((s) => s.toggleThemeMode);
  const draftTheme = useCageStore((s) => s.draftTheme);
  const setDraftTheme = useCageStore((s) => s.setDraftTheme);
  const refreshData = useCageStore((s) => s.refreshData);

  const activeStored = themes.find((th) => th.id === uiSettings.active_theme_id) || themes[0];
  const cfg: ThemeConfig | null = draftTheme || activeStored?.config || null;

  const [notice, setNotice] = useState<string | null>(null);
  const [previewMascotMode, setPreviewMascotMode] = useState<MascotMode>('idle');
  const importRef = useRef<HTMLInputElement | null>(null);
  const bgImgRef = useRef<HTMLInputElement | null>(null);
  const mascotImgRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    return () => {
      setDraftTheme(null);
    };
  }, [setDraftTheme]);

  if (!cfg) return null;

  const patch = (updater: (c: ThemeConfig) => ThemeConfig) => {
    setDraftTheme(updater(structuredClone(cfg)));
  };

  const handleSave = async () => {
    try {
      await api.saveTheme(cfg.id, cfg.name, cfg);
      await refreshData();
      setDraftTheme(null);
      setNotice(`"${cfg.name}" ✓`);
    } catch (e) {
      setNotice((e as Error).message);
    }
  };

  const handleDuplicate = async () => {
    const slug = `${cfg.id}-copy-${Date.now().toString().slice(-4)}`;
    const dup: ThemeConfig = { ...structuredClone(cfg), id: slug, name: `${cfg.name} Copy` };
    await api.saveTheme(dup.id, dup.name, dup);
    await refreshData();
    await switchTheme(dup.id);
    setNotice(`"${dup.name}" ✓`);
  };

  const handleCreateBlank = async () => {
    const slug = `custom-${Date.now().toString().slice(-5)}`;
    const next: ThemeConfig = { ...structuredClone(cfg), id: slug, name: `Custom ${slug}` };
    await api.saveTheme(next.id, next.name, next);
    await refreshData();
    await switchTheme(next.id);
    setNotice(`"${next.name}" ✓`);
  };

  const handleImport = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const f = e.target.files?.[0];
    if (!f) return;
    try {
      const parsed = JSON.parse(await f.text());
      const imported = await api.importTheme(parsed);
      await refreshData();
      await switchTheme(imported.id);
      setNotice(`"${imported.name}" ✓`);
    } catch (err) {
      setNotice((err as Error).message);
    } finally {
      e.target.value = '';
    }
  };

  return (
    <div style={{ display: 'grid', gridTemplateColumns: '1fr 410px', gap: 14, alignItems: 'start' }}>
      <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
        <ThemedPanel
          title={t.appearance.themesTitle}
          right={
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
              <button className="btn" onClick={() => void handleCreateBlank()}><Plus size={12} /> {t.appearance.create}</button>
              <button className="btn" onClick={() => void handleDuplicate()}><CopyPlus size={12} /> {t.appearance.duplicate}</button>
              <button className="btn primary" onClick={() => void handleSave()}><Save size={12} /> {t.appearance.save}</button>
              <input ref={importRef} type="file" accept=".cagetheme,.json" hidden onChange={handleImport} />
              <button className="btn" onClick={() => importRef.current?.click()}><Upload size={12} /> {t.appearance.importBtn}</button>
              <a className="btn" href={`/api/themes/${cfg.id}/export`} download={`${cfg.id}.cagetheme`} style={{ textDecoration: 'none' }}>
                <Download size={12} /> {t.appearance.exportBtn}
              </a>
              <button className="btn" onClick={() => setDraftTheme(null)}><RotateCcw size={12} /> {t.appearance.reset}</button>
            </div>
          }
        >
          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(4, minmax(0, 1fr))', gap: 10 }}>
            {themes.map((th) => {
              const active = cfg.id === th.id;
              return (
                <div
                  key={th.id}
                  onClick={() => void switchTheme(th.id)}
                  style={{
                    padding: 10,
                    borderRadius: 'var(--radius)',
                    border: `2px solid ${active ? 'var(--primary)' : 'var(--border)'}`,
                    background: th.config.palette.bg,
                    color: th.config.palette.text,
                    cursor: 'pointer',
                    position: 'relative',
                  }}
                >
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 6, paddingRight: !th.builtin ? 26 : 0 }}>
                    <div style={{ fontWeight: 700, fontSize: 12 }}>{th.name}</div>
                    <span
                      style={{
                        display: 'inline-flex',
                        alignItems: 'center',
                        gap: 3,
                        fontSize: 9,
                        fontWeight: 700,
                        letterSpacing: '0.04em',
                        padding: '2px 5px',
                        borderRadius: 4,
                        border: '1px solid var(--border)',
                        background: th.config.mode === 'dark' ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.75)',
                        color: th.config.mode === 'dark' ? '#e5edf7' : '#111827',
                        flexShrink: 0,
                      }}
                    >
                      {th.config.mode === 'dark' ? <Moon size={9} /> : <Sun size={9} />}
                      {th.config.mode.toUpperCase()}
                    </span>
                  </div>
                  <div style={{ display: 'flex', gap: 5, marginTop: 8 }}>
                    {[th.config.palette.surface, th.config.palette.primary, th.config.palette.secondary, th.config.palette.accent].map((col, idx) => (
                      <span key={idx} style={{ width: 16, height: 16, borderRadius: 4, background: col, border: '1px solid rgba(255,255,255,0.2)' }} />
                    ))}
                  </div>
                  {!th.builtin && (
                    <button
                      className="btn"
                      style={{ position: 'absolute', top: 6, right: 6, padding: 3 }}
                      onClick={async (e) => {
                        e.stopPropagation();
                        await api.deleteTheme(th.id);
                        await refreshData();
                      }}
                    >
                      <Trash2 size={11} />
                    </button>
                  )}
                </div>
              );
            })}
          </div>
          {notice && <div style={{ marginTop: 8, fontSize: 12, color: 'var(--primary)' }}>{notice}</div>}
        </ThemedPanel>

        <ThemedPanel title={t.appearance.previewTitle}>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 250px', gap: 12, alignItems: 'center' }}>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
              <div style={{ fontSize: 18, fontWeight: 700 }}>{cfg.name}</div>
              <div style={{ color: 'var(--muted)', fontSize: 12 }}>
                {t.appearance.previewDesc} ({cfg.shape.radiusPx}px, glow {cfg.effects.glowIntensity})
              </div>
              <div style={{ display: 'flex', gap: 8 }}>
                <button className="btn primary">{t.appearance.primaryBtn}</button>
                <button className="btn">{t.appearance.secondaryBtn}</button>
              </div>
              <div className="progress-track">
                <div className="progress-fill" style={{ width: '74%' }} />
              </div>
              <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
                {(['idle', 'working', 'escape', 'sleep', 'error', 'happy'] as MascotMode[]).map((st) => (
                  <button key={st} className="btn" style={{ padding: '3px 8px', fontSize: 11 }} onClick={() => setPreviewMascotMode(st)}>
                    {st}
                  </button>
                ))}
              </div>
            </div>
            <CodexMascotWidget previewState={previewMascotMode} />
          </div>
        </ThemedPanel>
      </div>

      <ThemedPanel title={t.appearance.controlsTitle}>
        <div style={{ display: 'flex', flexDirection: 'column', gap: 10, fontSize: 12 }}>
          <label style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <span>{t.appearance.themeName}</span>
            <input className="input" value={cfg.name} onChange={(e) => patch((c) => ({ ...c, name: e.target.value }))} style={{ width: 190 }} />
          </label>

          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <span>{t.appearance.modeVariant}</span>
            <div style={{ display: 'flex', gap: 6 }}>
              {(['dark', 'light'] as const).map((m) => {
                const active = cfg.mode === m;
                const fam = resolveThemeFamily(cfg);
                const hasPair = themes.some((th) => resolveThemeFamily(th.config) === fam && th.config.mode === m);
                return (
                  <button
                    key={m}
                    type="button"
                    className={`btn ${active ? 'primary' : ''}`}
                    style={{ padding: '4px 10px', fontSize: 11 }}
                    onClick={() => {
                      if (cfg.mode === m) return;
                      if (!draftTheme && hasPair) {
                        void toggleThemeMode();
                      } else {
                        patch((c) => adaptThemePaletteForMode(c, m));
                      }
                    }}
                  >
                    {m === 'dark' ? <Moon size={12} /> : <Sun size={12} />}
                    {m === 'dark' ? t.appearance.darkMode : t.appearance.lightMode}
                  </button>
                );
              })}
            </div>
          </div>

          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(4, 1fr)', gap: 8 }}>
            {(['bg', 'surface', 'text', 'border', 'primary', 'secondary', 'accent', 'danger'] as const).map((k) => (
              <label key={k} style={{ display: 'flex', flexDirection: 'column', gap: 3, fontSize: 10, color: 'var(--muted)' }}>
                {k}
                <input
                  type="color"
                  value={cfg.palette[k]}
                  onChange={(e) => patch((c) => ({ ...c, palette: { ...c.palette, [k]: e.target.value } }))}
                  style={{ width: '100%', height: 28, border: '1px solid var(--border)', background: 'transparent', cursor: 'pointer' }}
                />
              </label>
            ))}
          </div>

          <label style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <span>{t.appearance.fontFamily}</span>
            <select className="select" value={cfg.typography.fontFamily} onChange={(e) => patch((c) => ({ ...c, typography: { ...c.typography, fontFamily: e.target.value } }))} style={{ width: 195 }}>
              {FONTS.map((f) => <option key={f} value={f}>{f.split(',')[0].replace(/'/g, '')}</option>)}
            </select>
          </label>

          <label style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <span>{t.appearance.radius} ({cfg.shape.radiusPx}px)</span>
            <input type="range" min={0} max={32} value={cfg.shape.radiusPx} onChange={(e) => patch((c) => ({ ...c, shape: { ...c.shape, radiusPx: +e.target.value } }))} />
          </label>

          <label style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <span>{t.appearance.opacity} ({cfg.effects.panelOpacity}%)</span>
            <input type="range" min={55} max={100} value={cfg.effects.panelOpacity} onChange={(e) => patch((c) => ({ ...c, effects: { ...c.effects, panelOpacity: +e.target.value } }))} />
          </label>

          <label style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <span>{t.appearance.glow} ({cfg.effects.glowIntensity})</span>
            <input type="range" min={0} max={100} value={cfg.effects.glowIntensity} onChange={(e) => patch((c) => ({ ...c, effects: { ...c.effects, glowIntensity: +e.target.value } }))} />
          </label>

          <label style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <span>{t.appearance.bgFx} ({cfg.effects.backgroundEffect}%)</span>
            <input type="range" min={0} max={100} value={cfg.effects.backgroundEffect} onChange={(e) => patch((c) => ({ ...c, effects: { ...c.effects, backgroundEffect: +e.target.value } }))} />
          </label>

          <label style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <span>{t.appearance.chartStyle}</span>
            <select className="select" value={cfg.chartStyle} onChange={(e) => patch((c) => ({ ...c, chartStyle: e.target.value as ThemeConfig['chartStyle'] }))}>
              <option value="neon">Neon Glow</option>
              <option value="minimal">Apple Minimal</option>
              <option value="retro">XP Retro</option>
              <option value="hatched">Blacksite Hatched</option>
            </select>
          </label>

          <label style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <span>{t.appearance.windowChrome}</span>
            <select className="select" value={cfg.shape.windowStyle} onChange={(e) => patch((c) => ({ ...c, shape: { ...c.shape, windowStyle: e.target.value as ThemeConfig['shape']['windowStyle'] } }))}>
              <option value="cyber">Cyberpunk</option>
              <option value="macos">Pure Minimal</option>
              <option value="xp">Windows XP Luna</option>
              <option value="brutalist">Blacksite Brutalist</option>
            </select>
          </label>

          <label style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <span>{t.appearance.density}</span>
            <select className="select" value={cfg.shape.density} onChange={(e) => patch((c) => ({ ...c, shape: { ...c.shape, density: e.target.value as ThemeConfig['shape']['density'] } }))}>
              <option value="compact">Compact</option>
              <option value="comfortable">Comfortable</option>
              <option value="spacious">Spacious</option>
            </select>
          </label>

          <label style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <span>{t.appearance.mascotGeometry}</span>
            <div style={{ display: 'flex', gap: 6 }}>
              <select className="select" value={cfg.mascot.cage} onChange={(e) => patch((c) => ({ ...c, mascot: { ...c.mascot, cage: e.target.value as 'round' | 'hex' | 'square' } }))}>
                <option value="round">Round</option>
                <option value="hex">Hex</option>
                <option value="square">Square</option>
              </select>
              <select className="select" value={cfg.mascot.head} onChange={(e) => patch((c) => ({ ...c, mascot: { ...c.mascot, head: e.target.value as 'cloud' | 'round' | 'square' } }))}>
                <option value="cloud">Cloud</option>
                <option value="round">Round</option>
                <option value="square">Square</option>
              </select>
            </div>
          </label>

          <label style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <input type="checkbox" checked={cfg.effects.decorationsEnabled} onChange={(e) => patch((c) => ({ ...c, effects: { ...c.effects, decorationsEnabled: e.target.checked } }))} />
            {t.appearance.decorationsToggle}
          </label>

          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
            <input ref={bgImgRef} type="file" accept="image/png,image/jpeg,image/webp,image/gif" hidden onChange={async (e) => {
              const f = e.target.files?.[0]; if (!f) return;
              try { const uri = await readSafeImageFile(f); patch((c) => ({ ...c, bgImage: uri })); } catch (err) { setNotice((err as Error).message); }
            }} />
            <button className="btn" onClick={() => bgImgRef.current?.click()}>{t.appearance.uploadBg}</button>
            {cfg.bgImage && <button className="btn" onClick={() => patch((c) => ({ ...c, bgImage: undefined }))}>{t.appearance.clearBg}</button>}

            <input ref={mascotImgRef} type="file" accept="image/gif,image/webp,image/apng,image/png" hidden onChange={async (e) => {
              const f = e.target.files?.[0]; if (!f) return;
              try { const uri = await readSafeImageFile(f); patch((c) => ({ ...c, mascotMediaUrl: uri })); } catch (err) { setNotice((err as Error).message); }
            }} />
            <button className="btn" onClick={() => mascotImgRef.current?.click()}>{t.appearance.uploadMascot}</button>
            {cfg.mascotMediaUrl && <button className="btn" onClick={() => patch((c) => ({ ...c, mascotMediaUrl: undefined }))}>{t.appearance.useSvgMascot}</button>}
          </div>
        </div>
      </ThemedPanel>
    </div>
  );
};
