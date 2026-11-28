import React, { useEffect, useState } from 'react';
import { motion } from 'motion/react';
import { api } from './api';
import { LiveTelemetryBar } from './components/LiveTelemetryBar';
import { TopNav } from './components/TopNav';
import { AccountsPage } from './pages/AccountsPage';
import { AppearancePage } from './pages/AppearancePage';
import { DashboardPage } from './pages/DashboardPage';
import { GatewayPage } from './pages/GatewayPage';
import { LogsPage } from './pages/LogsPage';
import { NodesPage } from './pages/NodesPage';
import { SettingsPage } from './pages/SettingsPage';
import { useCageStore } from './store/useCageStore';

export const App: React.FC = () => {
  const activeTab = useCageStore((s) => s.activeTab);
  const setTab = useCageStore((s) => s.setTab);
  const lang = useCageStore((s) => s.uiSettings.language || 'ru');
  const bootstrap = useCageStore((s) => s.bootstrap);
  const refreshData = useCageStore((s) => s.refreshData);
  const refreshTelemetry = useCageStore((s) => s.refreshTelemetry);
  const setWindowHidden = useCageStore((s) => s.setWindowHidden);
  const reducedMotion = useCageStore((s) => s.uiSettings.reduced_motion || s.uiSettings.low_performance);
  const error = useCageStore((s) => s.error);
  const [availablePatchTag, setAvailablePatchTag] = useState<string | null>(null);

  useEffect(() => {
    void bootstrap();

    void api
      .getUpdateStatus()
      .then((snap) => {
        if (snap.update_available && snap.latest_release) {
          setAvailablePatchTag(snap.latest_release.tag_name);
        } else if (snap.config.auto_check && snap.state === 'idle') {
          return api.checkUpdates().then((checked) => {
            if (checked.update_available && checked.latest_release) {
              setAvailablePatchTag(checked.latest_release.tag_name);
            }
          });
        }
      })
      .catch(() => {});

    const telTimer = setInterval(() => {
      if (!document.hidden) void refreshTelemetry();
    }, 3500);

    const dataTimer = setInterval(() => {
      if (!document.hidden) void refreshData();
    }, 5000);

    const visHandler = () => {
      setWindowHidden(document.hidden);
    };
    const minHandler = (e: Event) => {
      const detail = (e as CustomEvent<boolean>).detail;
      setWindowHidden(Boolean(detail) || document.hidden);
    };
    document.addEventListener('visibilitychange', visHandler);
    window.addEventListener('cage:minimized', minHandler);

    const wsProto = window.location.protocol === 'https:' ? 'wss://' : 'ws://';
    let ws: WebSocket | null = null;
    try {
      ws = new WebSocket(`${wsProto}${window.location.host}/ws/events`);
      ws.onmessage = () => {
        void refreshData();
      };
    } catch {
      // ignore WS failure during offline preview
    }

    return () => {
      clearInterval(telTimer);
      clearInterval(dataTimer);
      document.removeEventListener('visibilitychange', visHandler);
      window.removeEventListener('cage:minimized', minHandler);
      ws?.close();
    };
  }, [bootstrap, refreshData, refreshTelemetry, setWindowHidden]);

  const renderPage = () => {
    switch (activeTab) {
      case 'dashboard':
        return <DashboardPage />;
      case 'accounts':
        return <AccountsPage />;
      case 'nodes':
        return <NodesPage />;
      case 'gateway':
        return <GatewayPage />;
      case 'logs':
        return <LogsPage />;
      case 'appearance':
        return <AppearancePage />;
      case 'settings':
        return <SettingsPage />;
    }
  };

  return (
    <div className="app-shell">
      <TopNav />
      <main className="main-content">
        {availablePatchTag && (
          <div className="cage-card" style={{ marginBottom: 12, borderColor: 'var(--accent)', fontSize: 12, display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 10 }}>
            <span>
              {lang === 'ru'
                ? `Доступно обновление CAGE CODEX (${availablePatchTag}) на GitHub`
                : `CAGE CODEX update (${availablePatchTag}) available on GitHub`}
            </span>
            <div style={{ display: 'flex', gap: 6 }}>
              <button className="btn primary" onClick={() => setTab('settings')}>
                {lang === 'ru' ? 'Перейти к патчу' : 'Open Updater'}
              </button>
              <button className="btn" onClick={() => setAvailablePatchTag(null)}>
                ✕
              </button>
            </div>
          </div>
        )}
        {error && (
          <div className="cage-card" style={{ marginBottom: 12, borderColor: 'var(--danger)', color: 'var(--danger)', fontSize: 12, display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 10 }}>
            <span>{error}</span>
            <button className="btn" onClick={() => void bootstrap()}>
              Retry / Повтор
            </button>
          </div>
        )}
        <motion.div
          key={activeTab}
          initial={reducedMotion ? false : { opacity: 0, y: 4 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: 0.12 }}
        >
          {renderPage()}
        </motion.div>
      </main>
      <LiveTelemetryBar />
    </div>
  );
};

export default App;
