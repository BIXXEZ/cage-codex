import React, { useState } from 'react';
import { ThemedPanel } from '../components/ThemedPanel';
import { useT } from '../i18n/translations';
import { useCageStore } from '../store/useCageStore';

export const LogsPage: React.FC = () => {
  const t = useT();
  const overview = useCageStore((s) => s.overview);
  const [filter, setFilter] = useState('');

  const events = (overview?.events || []).filter(
    (e) =>
      !filter ||
      e.message.toLowerCase().includes(filter.toLowerCase()) ||
      e.module.toLowerCase().includes(filter.toLowerCase()),
  );
  const requests = (overview?.requests || []).filter(
    (r) =>
      !filter ||
      r.model.toLowerCase().includes(filter.toLowerCase()) ||
      r.endpoint.toLowerCase().includes(filter.toLowerCase()),
  );

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
        <input
          className="input"
          placeholder={t.logs.filterPh}
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
          style={{ width: 320 }}
        />
      </div>

      <ThemedPanel title={`${t.logs.requestsTitle} (${requests.length})`}>
        <div style={{ maxHeight: 280, overflowY: 'auto' }}>
          <table style={{ width: '100%', borderCollapse: 'collapse', fontSize: 12 }}>
            <thead>
              <tr style={{ textAlign: 'left', color: 'var(--muted)', borderBottom: '1px solid var(--border)' }}>
                <th style={{ padding: 6 }}>{t.logs.time}</th>
                <th style={{ padding: 6 }}>{t.logs.endpoint}</th>
                <th style={{ padding: 6 }}>{t.logs.model}</th>
                <th style={{ padding: 6 }}>{t.logs.tokensCol}</th>
                <th style={{ padding: 6 }}>{t.logs.duration}</th>
                <th style={{ padding: 6 }}>{t.logs.status}</th>
              </tr>
            </thead>
            <tbody>
              {requests.map((r) => {
                const cached = r.cached_input_tokens ?? 0;
                const uncachedIn = Math.max(0, (r.prompt_tokens ?? 0) - cached);
                return (
                  <tr key={r.id} className="tabular" style={{ borderBottom: '1px solid var(--border)' }}>
                    <td style={{ padding: 6 }}>{new Date(r.created_at).toLocaleString()}</td>
                    <td style={{ padding: 6 }}>{r.endpoint}</td>
                    <td style={{ padding: 6 }}>{r.model}</td>
                    <td style={{ padding: 6 }}>{uncachedIn} / {r.completion_tokens ?? 0} / {cached}</td>
                    <td style={{ padding: 6 }}>{r.duration_ms}ms</td>
                    <td style={{ padding: 6, color: r.status_code < 400 ? 'var(--accent)' : 'var(--danger)' }}>
                      {r.status_code} {r.error_category || ''}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </ThemedPanel>

      <ThemedPanel title={`${t.logs.eventsTitle} (${events.length})`}>
        <div style={{ maxHeight: 280, overflowY: 'auto' }}>
          <table style={{ width: '100%', borderCollapse: 'collapse', fontSize: 12 }}>
            <thead>
              <tr style={{ textAlign: 'left', color: 'var(--muted)', borderBottom: '1px solid var(--border)' }}>
                <th style={{ padding: 6 }}>{t.logs.time}</th>
                <th style={{ padding: 6 }}>{t.logs.level}</th>
                <th style={{ padding: 6 }}>{t.logs.module}</th>
                <th style={{ padding: 6 }}>{t.logs.message}</th>
              </tr>
            </thead>
            <tbody>
              {events.map((ev) => (
                <tr key={ev.id} style={{ borderBottom: '1px solid var(--border)' }}>
                  <td className="tabular" style={{ padding: 6 }}>{new Date(ev.created_at).toLocaleString()}</td>
                  <td style={{ padding: 6, color: ev.level === 'ERROR' ? 'var(--danger)' : ev.level === 'WARN' ? 'var(--warning)' : 'var(--accent)' }}>
                    {ev.level}
                  </td>
                  <td className="tabular" style={{ padding: 6 }}>{ev.module}</td>
                  <td style={{ padding: 6 }}>{ev.message}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </ThemedPanel>
    </div>
  );
};
