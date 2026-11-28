import React from 'react';
import {
  Activity,
  Eye,
  EyeOff,
  FileText,
  Globe,
  LayoutDashboard,
  Moon,
  Network,
  Palette,
  Pencil,
  Server,
  Settings,
  Sun,
  Users,
} from 'lucide-react';
import { useT } from '../i18n/translations';
import { useCageStore } from '../store/useCageStore';
import type { NavTab } from '../types';

const NAV_ICONS: { id: NavTab; icon: React.FC<{ size?: number }> }[] = [
  { id: 'dashboard', icon: LayoutDashboard },
  { id: 'accounts', icon: Users },
  { id: 'nodes', icon: Network },
  { id: 'gateway', icon: Server },
  { id: 'logs', icon: FileText },
  { id: 'appearance', icon: Palette },
  { id: 'settings', icon: Settings },
];

export const TopNav: React.FC = () => {
  const t = useT();
  const activeTab = useCageStore((s) => s.activeTab);
  const setTab = useCageStore((s) => s.setTab);
  const themes = useCageStore((s) => s.themes);
  const uiSettings = useCageStore((s) => s.uiSettings);
  const setLanguage = useCageStore((s) => s.setLanguage);
  const switchTheme = useCageStore((s) => s.switchTheme);
  const toggleThemeMode = useCageStore((s) => s.toggleThemeMode);
  const togglePrivacyMode = useCageStore((s) => s.togglePrivacyMode);
  const editMode = useCageStore((s) => s.editMode);
  const setEditMode = useCageStore((s) => s.setEditMode);
  const activeTheme = useCageStore((s) => s.getActiveThemeConfig());
  const windowStyle = activeTheme?.shape.windowStyle || 'cyber';
  const lang = uiSettings.language || 'ru';

  return (
    <>
      {windowStyle === 'xp' && (
        <div>
          <div className="xp-titlebar">
            <span>CAGE CODEX v1.0</span>
            <span style={{ fontFamily: 'monospace', fontSize: 11 }}>[ _ ] [ □ ] [ X ]</span>
          </div>
          <div className="xp-menubar">
            <span style={{ cursor: 'pointer' }} onClick={() => setTab('dashboard')}>{t.xpMenu.file}</span>
            <span style={{ cursor: 'pointer' }} onClick={() => setTab('accounts')}>{t.xpMenu.accounts}</span>
            <span style={{ cursor: 'pointer' }} onClick={() => setTab('nodes')}>{t.xpMenu.nodes}</span>
            <span style={{ cursor: 'pointer' }} onClick={() => setTab('appearance')}>{t.xpMenu.tools}</span>
            <span style={{ cursor: 'pointer' }} onClick={() => setTab('settings')}>{t.xpMenu.help}</span>
          </div>
        </div>
      )}

      <header className="topbar">
        <div className="brand-wrap">
          {windowStyle === 'macos' && (
            <div style={{ display: 'flex', gap: 6, marginRight: 6 }}>
              <span style={{ width: 10, height: 10, borderRadius: '50%', background: '#ff5f57' }} />
              <span style={{ width: 10, height: 10, borderRadius: '50%', background: '#febc2e' }} />
              <span style={{ width: 10, height: 10, borderRadius: '50%', background: '#28c840' }} />
            </div>
          )}
          <svg
            width="28"
            height="28"
            viewBox="0 0 32 32"
            fill="none"
            aria-label="CAGE CODEX Icon"
            style={{ flexShrink: 0 }}
          >
            <rect x="2" y="2" width="28" height="28" rx="7" fill="var(--surface-solid)" stroke="var(--primary)" strokeWidth="1.6" />
            {/* Codex cloud mascot head */}
            <path
              d="M9.5 22.5c-2.2 0-4-1.7-4-3.8 0-1.6 1-3 2.5-3.6-.1-.4-.1-.8-.1-1.2 0-2.5 2-4.5 4.5-4.5.7 0 1.4.2 2 .5.8-1.5 2.4-2.4 4.2-2.4 2.7 0 4.9 2.2 4.9 4.9 0 .4-.1.9-.2 1.3 1.8.6 3.1 2.2 3.1 4.2 0 2.5-2 4.6-4.5 4.6H9.5z"
              fill="var(--secondary)"
              opacity="0.22"
            />
            <path
              d="M10.2 22c-1.9 0-3.5-1.5-3.5-3.4 0-1.5 1-2.8 2.4-3.2-.1-.3-.1-.7-.1-1.1 0-2.2 1.8-4 4-4 .7 0 1.4.2 2 .5.7-1.3 2.1-2.1 3.7-2.1 2.4 0 4.3 1.9 4.3 4.3 0 .4 0 .8-.1 1.1 1.5.5 2.6 1.9 2.6 3.6 0 2.1-1.7 3.8-3.8 3.8l-11.5.5z"
              fill="#5d84ff"
              stroke="var(--text)"
              strokeWidth="1.1"
            />
            {/* Visor & >_ face */}
            <rect x="10.2" y="13.4" width="11.6" height="6.8" rx="2.4" fill="#0d1734" />
            <path d="M12.3 15.2l2.1 1.5-2.1 1.5" stroke="#74faff" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" />
            <line x1="16" y1="18.2" x2="19.5" y2="18.2" stroke="#74faff" strokeWidth="1.5" strokeLinecap="round" />
            {/* Cage bars over the face */}
            <line x1="8.5" y1="5" x2="8.5" y2="27" stroke="var(--text)" strokeWidth="1.6" strokeLinecap="round" opacity="0.92" />
            <line x1="13.5" y1="5" x2="13.5" y2="27" stroke="var(--text)" strokeWidth="1.6" strokeLinecap="round" opacity="0.92" />
            <line x1="18.5" y1="5" x2="18.5" y2="27" stroke="var(--text)" strokeWidth="1.6" strokeLinecap="round" opacity="0.92" />
            <line x1="23.5" y1="5" x2="23.5" y2="27" stroke="var(--text)" strokeWidth="1.6" strokeLinecap="round" opacity="0.92" />
            <line x1="6.2" y1="5.8" x2="25.8" y2="5.8" stroke="var(--primary)" strokeWidth="1.8" strokeLinecap="round" />
            <line x1="6.2" y1="26.2" x2="25.8" y2="26.2" stroke="var(--primary)" strokeWidth="1.8" strokeLinecap="round" />
          </svg>
          <span>CAGE CODEX</span>
        </div>

        <nav className="nav-pills" aria-label="Main navigation">
          {NAV_ICONS.map((item) => {
            const Icon = item.icon;
            const active = activeTab === item.id;
            return (
              <button
                key={item.id}
                className={`nav-pill ${active ? 'active' : ''}`}
                onClick={() => setTab(item.id)}
              >
                <Icon size={14} />
                <span>{t.nav[item.id]}</span>
              </button>
            );
          })}
        </nav>

        <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
          <div
            role="group"
            aria-label={t.top.languageTitle}
            title={t.top.languageTitle}
            style={{ display: 'inline-flex', border: 'var(--border-w) solid var(--border)', borderRadius: 'var(--radius)', overflow: 'hidden' }}
          >
            <button
              className={`btn ${lang === 'ru' ? 'primary' : ''}`}
              style={{ border: 'none', borderRadius: 0, padding: '4px 8px', fontSize: 11 }}
              onClick={() => void setLanguage('ru')}
            >
              <Globe size={11} /> RU
            </button>
            <button
              className={`btn ${lang === 'en' ? 'primary' : ''}`}
              style={{ border: 'none', borderRadius: 0, padding: '4px 8px', fontSize: 11 }}
              onClick={() => void setLanguage('en')}
            >
              EN
            </button>
          </div>

          <select
            className="select"
            aria-label={t.top.themeSwitcher}
            value={uiSettings.active_theme_id}
            onChange={(e) => void switchTheme(e.target.value)}
            style={{ padding: '4px 8px' }}
          >
            {themes.map((th) => (
              <option key={th.id} value={th.id}>
                {th.name}
              </option>
            ))}
          </select>

          <button
            className="btn"
            onClick={() => void toggleThemeMode()}
            title={t.top.toggleThemeMode}
            aria-label={t.top.toggleThemeMode}
            style={{ padding: '4px 8px' }}
          >
            {activeTheme?.mode === 'light' ? <Moon size={14} /> : <Sun size={14} />}
          </button>

          <button
            className={`btn ${uiSettings.privacy_mode ? 'primary' : ''}`}
            onClick={() => void togglePrivacyMode()}
            title={t.top.privacyTitle}
            aria-label={t.top.privacyTitle}
          >
            {uiSettings.privacy_mode ? <EyeOff size={14} /> : <Eye size={14} />}
          </button>

          {activeTab === 'dashboard' && (
            <button
              className={`btn ${editMode ? 'primary' : ''}`}
              onClick={() => setEditMode(!editMode)}
              title={t.edit.title}
            >
              <Pencil size={14} />
              <span>{editMode ? t.top.done : t.top.editMode}</span>
            </button>
          )}
          <Activity size={14} color="var(--accent)" />
        </div>
      </header>
    </>
  );
};
