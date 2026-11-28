import React, { useMemo } from 'react';
import { ThemedPanel } from './ThemedPanel';
import { useT } from '../i18n/translations';
import { useCageStore } from '../store/useCageStore';

const PLAN_WEIGHT: Record<string, number> = {
  Enterprise: 3,
  Pro: 2,
  Team: 1.5,
  Business: 1.5,
  Plus: 1,
  API: 1,
  Free: 0.4,
};

export const OverallStatsPanel: React.FC = () => {
  const t = useT();
  const overview = useCageStore((s) => s.overview);

  const stats = useMemo(() => {
    const bindings = overview?.bindings || [];
    const quotas = new Map((overview?.quotas || []).map((q) => [q.binding_id, q]));

    const onlineCount = bindings.filter(
      (b) => b.scheduler_state === 'READY' || b.scheduler_state === 'ACTIVE',
    ).length;

    let sum5h = 0;
    let w5h = 0;
    let sum7d = 0;
    let w7d = 0;

    for (const b of bindings) {
      const q = quotas.get(b.id);
      const weight = PLAN_WEIGHT[b.plan] ?? 1;
      if (q?.window_5h_used_pct != null) {
        sum5h += Math.max(0, Math.min(100, 100 - q.window_5h_used_pct)) * weight;
        w5h += weight;
      }
      if (q?.window_7d_used_pct != null) {
        sum7d += Math.max(0, Math.min(100, 100 - q.window_7d_used_pct)) * weight;
        w7d += weight;
      }
    }

    return {
      onlineCount,
      totalCount: bindings.length,
      rem5h: w5h > 0 ? sum5h / w5h : null,
      rem7d: w7d > 0 ? sum7d / w7d : null,
    };
  }, [overview]);

  const metricBoxStyle: React.CSSProperties = {
    display: 'flex',
    flexDirection: 'column',
    gap: 6,
    padding: '10px 12px',
    background: 'var(--surface-alt)',
    border: '1px solid var(--border)',
    borderRadius: 'var(--radius)',
  };

  return (
    <ThemedPanel title={t.stats.title} style={{ height: '100%' }}>
      <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
        <div style={metricBoxStyle}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'baseline' }}>
            <span style={{ fontSize: 12, color: 'var(--muted)' }}>{t.stats.onlineAccounts}</span>
            <span className="tabular" style={{ fontSize: 22, fontWeight: 700, color: 'var(--accent)' }}>
              {stats.onlineCount}
              <span style={{ fontSize: 12, color: 'var(--muted)', fontWeight: 500 }}>
                {' '}
                / {stats.totalCount}
              </span>
            </span>
          </div>
        </div>

        <div style={metricBoxStyle}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'baseline' }}>
            <span style={{ fontSize: 12, color: 'var(--muted)' }}>{t.stats.quota5h}</span>
            <span className="tabular" style={{ fontSize: 16, fontWeight: 700 }}>
              {stats.rem5h != null ? `${stats.rem5h.toFixed(1)}%` : t.stats.unknown}
            </span>
          </div>
          <div className="progress-track">
            <div
              className="progress-fill"
              style={{ width: `${stats.rem5h != null ? stats.rem5h : 0}%`, opacity: stats.rem5h != null ? 1 : 0.25 }}
            />
          </div>
        </div>

        <div style={metricBoxStyle}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'baseline' }}>
            <span style={{ fontSize: 12, color: 'var(--muted)' }}>{t.stats.quotaWeekly}</span>
            <span className="tabular" style={{ fontSize: 16, fontWeight: 700 }}>
              {stats.rem7d != null ? `${stats.rem7d.toFixed(1)}%` : t.stats.unknown}
            </span>
          </div>
          <div className="progress-track">
            <div
              className="progress-fill"
              style={{ width: `${stats.rem7d != null ? stats.rem7d : 0}%`, opacity: stats.rem7d != null ? 1 : 0.25 }}
            />
          </div>
        </div>
      </div>
    </ThemedPanel>
  );
};
