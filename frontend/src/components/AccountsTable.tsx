import React, { useEffect, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { useVirtualizer } from '@tanstack/react-virtual';
import { ArrowUpDown, Eye, EyeOff } from 'lucide-react';
import { ThemedPanel } from './ThemedPanel';
import { useT } from '../i18n/translations';
import { useCageStore } from '../store/useCageStore';
import type { CodexBinding } from '../types';

type SortKey = 'account' | 'plan' | 'status' | 'q5h' | 'q7d' | 'reset' | 'errors';

function maskEmail(
  email: string | null,
  label: string,
  index: number,
  privacy: boolean,
  prefix: string,
): string {
  if (privacy) {
    return `${prefix} #${String(index + 1).padStart(3, '0')}`;
  }
  const raw = email || label;
  const at = raw.indexOf('@');
  if (at <= 2) return raw;
  return `${raw.slice(0, 2)}***${raw.slice(at)}`;
}

function formatCountdown(iso: string | null | undefined, nowMs: number): string {
  if (!iso) return '—';
  const diff = Math.floor((Date.parse(iso) - nowMs) / 1000);
  if (!Number.isFinite(diff) || diff <= 0) return '—';
  const h = Math.floor(diff / 3600);
  const m = Math.floor((diff % 3600) / 60);
  const s = diff % 60;
  return `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
}

export const AccountsTable: React.FC = () => {
  const t = useT();
  const overview = useCageStore((s) => s.overview);
  const privacy = useCageStore((s) => s.uiSettings.privacy_mode);
  const togglePrivacy = useCageStore((s) => s.togglePrivacyMode);
  const setTab = useCageStore((s) => s.setTab);

  const [sortKey, setSortKey] = useState<SortKey>('account');
  const [sortAsc, setSortAsc] = useState(true);
  const [errorModal, setErrorModal] = useState<{ label: string; message: string } | null>(null);
  const [nowMs, setNowMs] = useState(() => Date.now());

  useEffect(() => {
    const timer = setInterval(() => setNowMs(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);

  const statusBadge = (state: CodexBinding['scheduler_state']): { text: string; color: string } => {
    switch (state) {
      case 'READY':
      case 'ACTIVE':
        return { text: t.accountsTable.statusOnline, color: 'var(--accent)' };
      case 'RATE_LIMITED':
      case 'COOLDOWN':
        return { text: t.accountsTable.statusCooldown, color: 'var(--warning)' };
      case 'AUTH_REQUIRED':
        return { text: t.accountsTable.statusAuthReq, color: 'var(--danger)' };
      case 'OFFLINE':
        return { text: t.accountsTable.statusOffline, color: 'var(--muted)' };
      default:
        return { text: t.accountsTable.statusError, color: 'var(--danger)' };
    }
  };

  const rows = useMemo(() => {
    const bindings = overview?.bindings || [];
    const quotas = new Map((overview?.quotas || []).map((q) => [q.binding_id, q]));

    const mapped = bindings.map((b, idx) => {
      const q = quotas.get(b.id);
      const q5h =
        q?.window_5h_used_pct != null ? Math.max(0, Math.min(100, 100 - q.window_5h_used_pct)) : null;
      const q7d =
        q?.window_7d_used_pct != null ? Math.max(0, Math.min(100, 100 - q.window_7d_used_pct)) : null;
      const resetIso = b.cooldown_until || q?.window_5h_reset_at || null;
      return { binding: b, idx, q5h, q7d, resetIso };
    });

    mapped.sort((a, b) => {
      const mul = sortAsc ? 1 : -1;
      switch (sortKey) {
        case 'account':
          return mul * a.binding.account_label.localeCompare(b.binding.account_label);
        case 'plan':
          return mul * a.binding.plan.localeCompare(b.binding.plan);
        case 'status':
          return mul * a.binding.scheduler_state.localeCompare(b.binding.scheduler_state);
        case 'q5h':
          return mul * ((a.q5h ?? -1) - (b.q5h ?? -1));
        case 'q7d':
          return mul * ((a.q7d ?? -1) - (b.q7d ?? -1));
        case 'reset':
          return mul * (a.resetIso || '').localeCompare(b.resetIso || '');
        case 'errors':
          return mul * (a.binding.fail_streak - b.binding.fail_streak);
      }
    });
    return mapped;
  }, [overview, sortKey, sortAsc]);

  const parentRef = useRef<HTMLDivElement | null>(null);
  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => parentRef.current,
    estimateSize: () => 35,
    overscan: 8,
  });

  const toggleSort = (k: SortKey) => {
    if (sortKey === k) setSortAsc(!sortAsc);
    else {
      setSortKey(k);
      setSortAsc(true);
    }
  };

  const thStyle: React.CSSProperties = {
    padding: '6px 8px',
    fontSize: 11,
    color: 'var(--muted)',
    cursor: 'pointer',
    userSelect: 'none',
    borderBottom: '1px solid var(--border)',
    textAlign: 'left',
  };

  return (
    <ThemedPanel
      title={t.accountsTable.title}
      right={
        <button className="btn" style={{ padding: '4px 8px' }} onClick={() => void togglePrivacy()}>
          {privacy ? <EyeOff size={13} /> : <Eye size={13} />}
          <span>{privacy ? t.accountsTable.private : t.accountsTable.visible}</span>
        </button>
      }
    >
      <div style={{ display: 'grid', gridTemplateColumns: '2fr 0.8fr 1fr 1.1fr 1.1fr 1fr 0.7fr', borderBottom: '1px solid var(--border)' }}>
        {(
          [
            ['account', t.accountsTable.colAccount],
            ['plan', t.accountsTable.colPlan],
            ['status', t.accountsTable.colStatus],
            ['q5h', t.accountsTable.col5h],
            ['q7d', t.accountsTable.colWeekly],
            ['reset', t.accountsTable.colReset],
            ['errors', t.accountsTable.colErrors],
          ] as [SortKey, string][]
        ).map(([k, label]) => (
          <div key={k} style={thStyle} onClick={() => toggleSort(k)}>
            <span style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}>
              {label} <ArrowUpDown size={10} opacity={sortKey === k ? 1 : 0.35} />
            </span>
          </div>
        ))}
      </div>

      {rows.length === 0 ? (
        <div style={{ padding: 20, textAlign: 'center', color: 'var(--muted)', fontSize: 12 }}>
          {t.accountsTable.empty}
        </div>
      ) : (
        <div ref={parentRef} style={{ maxHeight: 230, overflowY: 'auto', position: 'relative' }}>
          <div style={{ height: virtualizer.getTotalSize(), position: 'relative', width: '100%' }}>
            {virtualizer.getVirtualItems().map((vi) => {
              const row = rows[vi.index];
              const b = row.binding;
              const badge = statusBadge(b.scheduler_state);
              const accountText = maskEmail(
                b.email,
                b.account_label,
                row.idx,
                privacy,
                t.accountsTable.maskedPrefix,
              );

              return (
                <div
                  key={b.id}
                  onClick={() => setTab('accounts', b.id)}
                  style={{
                    position: 'absolute',
                    top: 0,
                    left: 0,
                    width: '100%',
                    height: 35,
                    transform: `translateY(${vi.start}px)`,
                    display: 'grid',
                    gridTemplateColumns: '2fr 0.8fr 1fr 1.1fr 1.1fr 1fr 0.7fr',
                    alignItems: 'center',
                    padding: '0 8px',
                    borderBottom: '1px solid var(--border)',
                    cursor: 'pointer',
                    fontSize: 12,
                  }}
                >
                  <div className="tabular" style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                    {accountText}
                  </div>
                  <div>
                    <span
                      style={{
                        padding: '1px 7px',
                        borderRadius: 'var(--radius)',
                        border: '1px solid var(--border)',
                        fontSize: 11,
                      }}
                    >
                      {b.plan}
                    </span>
                  </div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                    <span style={{ width: 6, height: 6, borderRadius: '50%', background: badge.color }} />
                    <span>{badge.text}</span>
                  </div>
                  <div className="tabular" style={{ display: 'flex', alignItems: 'center', gap: 6, paddingRight: 10 }}>
                    <span style={{ minWidth: 32 }}>{row.q5h != null ? `${Math.round(row.q5h)}%` : '—'}</span>
                    {row.q5h != null && (
                      <div className="progress-track">
                        <div className="progress-fill" style={{ width: `${row.q5h}%` }} />
                      </div>
                    )}
                  </div>
                  <div className="tabular" style={{ display: 'flex', alignItems: 'center', gap: 6, paddingRight: 10 }}>
                    <span style={{ minWidth: 32 }}>{row.q7d != null ? `${Math.round(row.q7d)}%` : '—'}</span>
                    {row.q7d != null && (
                      <div className="progress-track">
                        <div className="progress-fill" style={{ width: `${row.q7d}%` }} />
                      </div>
                    )}
                  </div>
                  <div className="tabular" style={{ color: 'var(--muted)' }}>
                    {formatCountdown(row.resetIso, nowMs)}
                  </div>
                  <div>
                    {b.fail_streak > 0 ? (
                      <button
                        className="btn"
                        style={{ padding: '1px 7px', fontSize: 11, borderColor: 'var(--danger)', color: 'var(--danger)' }}
                        onClick={(e) => {
                          e.stopPropagation();
                          setErrorModal({
                            label: accountText,
                            message: b.last_error || 'Error recorded',
                          });
                        }}
                      >
                        {b.fail_streak}
                      </button>
                    ) : (
                      <span className="tabular" style={{ color: 'var(--muted)' }}>0</span>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      )}

      {errorModal && createPortal(
        <div
          onClick={() => setErrorModal(null)}
          style={{
            position: 'fixed',
            inset: 0,
            background: 'rgba(0,0,0,0.65)',
            display: 'grid',
            placeItems: 'center',
            zIndex: 120,
          }}
        >
          <div className="cage-card" style={{ maxWidth: 460, width: '90%' }} onClick={(e) => e.stopPropagation()}>
            <h3 style={{ margin: '0 0 8px', fontSize: 14 }}>{t.accountsTable.errorDetails} — {errorModal.label}</h3>
            <pre className="tabular" style={{ whiteSpace: 'pre-wrap', fontSize: 12, color: 'var(--danger)', margin: '0 0 12px' }}>
              {errorModal.message}
            </pre>
            <button className="btn primary" onClick={() => setErrorModal(null)}>
              {t.accountsTable.close}
            </button>
          </div>
        </div>,
        document.body,
      )}
    </ThemedPanel>
  );
};
