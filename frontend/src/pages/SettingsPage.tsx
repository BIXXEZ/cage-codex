import React, { useEffect, useState } from 'react';
import { api } from '../api';
import { ThemedPanel } from '../components/ThemedPanel';
import { useT } from '../i18n/translations';
import { useCageStore } from '../store/useCageStore';
import type { UiLanguage, UpdateStatusSnapshot } from '../types';

const fmtMB = (b: number) => `${(b / (1024 * 1024)).toFixed(1)} MB`;

export const SettingsPage: React.FC = () => {
  const t = useT();
  const uiSettings = useCageStore((s) => s.uiSettings);
  const updateUiSettings = useCageStore((s) => s.updateUiSettings);
  const setLanguage = useCageStore((s) => s.setLanguage);
  const setTab = useCageStore((s) => s.setTab);
  const storage = useCageStore((s) => s.overview?.storage);

  const [upd, setUpd] = useState<UpdateStatusSnapshot | null>(null);
  const [repoInput, setRepoInput] = useState('BIXXEZ/cage-codex');
  const [busyUpd, setBusyUpd] = useState(false);
  const [updNotice, setUpdNotice] = useState<string | null>(null);

  const loadUpdater = async () => {
    try {
      const snap = await api.getUpdateStatus();
      setUpd(snap);
      setRepoInput(snap.config.github_repo);
    } catch (e) {
      setUpdNotice(e instanceof Error ? e.message : String(e));
    }
  };

  useEffect(() => {
    void loadUpdater();
  }, []);

  useEffect(() => {
    if (!upd || (upd.state !== 'downloading' && upd.state !== 'installing')) return;
    const timer = setInterval(() => {
      void api.getUpdateStatus().then(setUpd).catch(() => {});
    }, 500);
    return () => clearInterval(timer);
  }, [upd?.state]);

  const handleSaveRepo = async () => {
    setBusyUpd(true);
    setUpdNotice(null);
    try {
      await api.saveUpdateConfig({ github_repo: repoInput });
      await loadUpdater();
    } catch (e) {
      setUpdNotice(e instanceof Error ? e.message : String(e));
    } finally {
      setBusyUpd(false);
    }
  };

  const handleToggleUpdCfg = async (patch: { auto_check?: boolean; include_prereleases?: boolean }) => {
    setBusyUpd(true);
    setUpdNotice(null);
    try {
      await api.saveUpdateConfig(patch);
      await loadUpdater();
    } catch (e) {
      setUpdNotice(e instanceof Error ? e.message : String(e));
    } finally {
      setBusyUpd(false);
    }
  };

  const handleCheckUpdates = async () => {
    setBusyUpd(true);
    setUpdNotice(null);
    try {
      const snap = await api.checkUpdates();
      setUpd(snap);
    } catch (e) {
      setUpdNotice(e instanceof Error ? e.message : String(e));
      await loadUpdater();
    } finally {
      setBusyUpd(false);
    }
  };

  const handleInstallPatch = async () => {
    setBusyUpd(true);
    setUpdNotice(null);
    try {
      const snap = await api.installUpdate();
      setUpd(snap);
    } catch (e) {
      setUpdNotice(e instanceof Error ? e.message : String(e));
    } finally {
      setBusyUpd(false);
    }
  };

  const isInstalling = upd?.state === 'downloading' || upd?.state === 'installing';

  return (
    <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(380px, 1fr))', gap: 14 }}>
      <ThemedPanel title={t.settings.uiTitle}>
        <div style={{ display: 'flex', flexDirection: 'column', gap: 12, fontSize: 13 }}>
          <label style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <span>{t.settings.languageLabel}</span>
            <select
              className="select"
              value={uiSettings.language || 'ru'}
              onChange={(e) => void setLanguage(e.target.value as UiLanguage)}
            >
              <option value="ru">Русский (RU)</option>
              <option value="en">English (EN)</option>
            </select>
          </label>

          <label style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <span>{t.settings.enableMascot}</span>
            <input
              type="checkbox"
              checked={uiSettings.mascot_enabled}
              onChange={(e) => void updateUiSettings({ mascot_enabled: e.target.checked })}
            />
          </label>

          <label style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <span>{t.settings.mascotFreq} ({uiSettings.mascot_frequency}%)</span>
            <input
              type="range"
              min={0}
              max={100}
              value={uiSettings.mascot_frequency}
              onChange={(e) => void updateUiSettings({ mascot_frequency: +e.target.value })}
            />
          </label>

          <label style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <span>{t.settings.privacyMode}</span>
            <input
              type="checkbox"
              checked={uiSettings.privacy_mode}
              onChange={(e) => void updateUiSettings({ privacy_mode: e.target.checked })}
            />
          </label>

          <label style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <span>{t.settings.lowPerf}</span>
            <input
              type="checkbox"
              checked={uiSettings.low_performance}
              onChange={(e) => void updateUiSettings({ low_performance: e.target.checked })}
            />
          </label>

          <label style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <span>{t.settings.reducedMotion}</span>
            <input
              type="checkbox"
              checked={uiSettings.reduced_motion}
              onChange={(e) => void updateUiSettings({ reduced_motion: e.target.checked })}
            />
          </label>

          <label style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <span>{t.settings.uiSounds}</span>
            <input
              type="checkbox"
              checked={uiSettings.ui_sounds}
              onChange={(e) => void updateUiSettings({ ui_sounds: e.target.checked })}
            />
          </label>

          <div style={{ paddingTop: 4 }}>
            <button className="btn primary" onClick={() => setTab('nodes')}>
              {t.settings.connectionQuickLink}
            </button>
          </div>
        </div>
      </ThemedPanel>

      <ThemedPanel title={t.settings.storageTitle}>
        {!storage ? (
          <div style={{ color: 'var(--muted)' }}>{t.settings.loadingStorage}</div>
        ) : (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 10, fontSize: 12 }}>
            <div>{t.settings.dataDir}: <code>{storage.data_dir}</code></div>
            <div>{t.settings.browserBin}: <code>{storage.browser_bin || 'Not found'}</code> ({fmtMB(storage.browser_engine_bytes)})</div>
            <div>{t.settings.profilesTotal} ({storage.per_profile_bytes.length}): <b>{fmtMB(storage.profiles_total_bytes)}</b></div>
            <div>{t.settings.sqliteDb}: <b>{fmtMB(storage.db_bytes)}</b></div>
            <div>
              {t.settings.totalFootprint}: <b>{fmtMB(storage.total_footprint_bytes)}</b> / {fmtMB(storage.budget_bytes)}{' '}
              <span style={{ color: storage.within_budget ? 'var(--accent)' : 'var(--danger)' }}>
                ({storage.within_budget ? t.settings.withinBudget : t.settings.overBudget})
              </span>
            </div>
            <div className="progress-track">
              <div
                className="progress-fill"
                style={{
                  width: `${Math.min(100, (storage.total_footprint_bytes / Math.max(1, storage.budget_bytes)) * 100)}%`,
                }}
              />
            </div>
          </div>
        )}
      </ThemedPanel>

      <ThemedPanel title={t.settings.updatesTitle}>
        <div style={{ display: 'flex', flexDirection: 'column', gap: 10, fontSize: 12 }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <span>{t.settings.currentVersion}</span>
            <code style={{ fontWeight: 700 }}>v{upd?.current_version || '0.1.0'}</code>
          </div>

          <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
            <span style={{ color: 'var(--muted)' }}>{t.settings.githubRepo}</span>
            <div style={{ display: 'flex', gap: 6 }}>
              <input
                className="input"
                style={{ flex: 1 }}
                value={repoInput}
                onChange={(e) => setRepoInput(e.target.value)}
                placeholder="BIXXEZ/cage-codex"
              />
              <button className="btn" disabled={busyUpd || isInstalling} onClick={() => void handleSaveRepo()}>
                {t.settings.saveRepo}
              </button>
            </div>
          </div>

          <label style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <span>{t.settings.autoCheckUpdates}</span>
            <input
              type="checkbox"
              checked={upd?.config.auto_check ?? true}
              onChange={(e) => void handleToggleUpdCfg({ auto_check: e.target.checked })}
            />
          </label>

          <label style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <span>{t.settings.includePrereleases}</span>
            <input
              type="checkbox"
              checked={upd?.config.include_prereleases ?? false}
              onChange={(e) => void handleToggleUpdCfg({ include_prereleases: e.target.checked })}
            />
          </label>

          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8, paddingTop: 2 }}>
            <button
              className="btn primary"
              disabled={busyUpd || isInstalling || upd?.state === 'checking'}
              onClick={() => void handleCheckUpdates()}
            >
              {upd?.state === 'checking' ? t.settings.checkingUpdates : t.settings.checkNow}
            </button>

            {upd?.update_available && upd.latest_release?.recommended_asset && (
              <button
                className="btn"
                style={{ borderColor: 'var(--accent)', color: 'var(--accent)' }}
                disabled={busyUpd || isInstalling}
                onClick={() => void handleInstallPatch()}
              >
                {isInstalling ? t.settings.installingPatch : `${t.settings.installPatch} (${upd.latest_release.tag_name})`}
              </button>
            )}

            {upd?.latest_release?.html_url && (
              <a
                className="btn"
                href={upd.latest_release.html_url}
                target="_blank"
                rel="noreferrer"
              >
                {t.settings.openReleasePage}
              </a>
            )}
          </div>

          {isInstalling && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
              <div style={{ display: 'flex', justifyContent: 'space-between' }}>
                <span>{upd?.message || t.settings.installingPatch}</span>
                <span>
                  {upd?.progress_pct != null ? `${upd.progress_pct.toFixed(0)}%` : ''}
                  {upd?.downloaded_bytes ? ` (${fmtMB(upd.downloaded_bytes)}${upd.total_bytes ? ` / ${fmtMB(upd.total_bytes)}` : ''})` : ''}
                </span>
              </div>
              <div className="progress-track">
                <div
                  className="progress-fill"
                  style={{ width: `${Math.min(100, upd?.progress_pct ?? 0)}%` }}
                />
              </div>
            </div>
          )}

          {!isInstalling && (updNotice || upd?.error || upd?.message) && (
            <div
              style={{
                padding: '6px 8px',
                borderRadius: 6,
                border: '1px solid var(--border)',
                color: updNotice || upd?.error ? 'var(--danger)' : upd?.update_available ? 'var(--accent)' : 'var(--muted)',
                background: 'var(--surface-alt)',
              }}
            >
              {updNotice || upd?.error || (upd?.update_available ? `${t.settings.patchAvailable}: ${upd.latest_release?.tag_name}` : upd?.message || t.settings.upToDate)}
              {upd?.sha256_verified && ` · ${t.settings.shaVerified}`}
            </div>
          )}

          {upd?.latest_release?.body && (
            <pre
              style={{
                margin: 0,
                padding: 8,
                maxHeight: 130,
                overflowY: 'auto',
                whiteSpace: 'pre-wrap',
                fontSize: 11,
                border: '1px solid var(--border)',
                borderRadius: 6,
                background: 'var(--bg)',
              }}
            >
              {upd.latest_release.body}
            </pre>
          )}

          {upd?.config.last_checked_at && (
            <div style={{ color: 'var(--muted)', fontSize: 11 }}>
              {t.settings.lastChecked}: {new Date(upd.config.last_checked_at).toLocaleString()}
            </div>
          )}
        </div>
      </ThemedPanel>
    </div>
  );
};
