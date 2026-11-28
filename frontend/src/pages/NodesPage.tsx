import React, { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { ClipboardPaste, Plus, RefreshCw, Save, Trash2, Upload } from 'lucide-react';
import { api } from '../api';
import { ThemedPanel } from '../components/ThemedPanel';
import { useT } from '../i18n/translations';
import { useCageStore } from '../store/useCageStore';
import type { ConnectionSettings } from '../types';

export const NodesPage: React.FC = () => {
  const t = useT();
  const overview = useCageStore((s) => s.overview);
  const connectionSettings = useCageStore((s) => s.connectionSettings);
  const saveConnectionSettings = useCageStore((s) => s.saveConnectionSettings);
  const refreshData = useCageStore((s) => s.refreshData);
  const nodes = overview?.nodes || [];

  const [label, setLabel] = useState('');
  const [scheme, setScheme] = useState<'http' | 'socks5h'>('http');
  const [host, setHost] = useState('');
  const [port, setPort] = useState('20000');
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [country, setCountry] = useState('US');
  const [city, setCity] = useState('');
  const [msg, setMsg] = useState<string | null>(null);

  const [pasteOpen, setPasteOpen] = useState(false);
  const [pasteText, setPasteText] = useState('');
  const [pasteCountry, setPasteCountry] = useState('US');
  const fileRef = useRef<HTMLInputElement | null>(null);

  const [connDraft, setConnDraft] = useState<ConnectionSettings | null>(null);
  useEffect(() => {
    if (connectionSettings) {
      setConnDraft(structuredClone(connectionSettings));
    }
  }, [connectionSettings]);

  const handleAdd = async (e: React.FormEvent) => {
    e.preventDefault();
    try {
      await api.createNode({
        label,
        scheme,
        host,
        port: Number(port) || 8080,
        username: username || undefined,
        password: password || undefined,
        country,
        city,
        timezone_expected: country === 'DE' ? 'Europe/Berlin' : 'America/New_York',
        lang_expected: country === 'DE' ? 'de-DE' : 'en-US',
      });
      setLabel('');
      setHost('');
      setUsername('');
      setPassword('');
      setMsg('DPAPI Vault ✓');
      await refreshData();
    } catch (err) {
      setMsg((err as Error).message);
    }
  };

  const handleImportFile = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const f = e.target.files?.[0];
    if (!f) return;
    try {
      const json = JSON.parse(await f.text());
      const res = await api.importNodesJson(Array.isArray(json) ? { nodes: json } : json);
      setMsg(`+${res.imported} (skip ${res.skipped})`);
      await refreshData();
    } catch (err) {
      setMsg((err as Error).message);
    } finally {
      e.target.value = '';
    }
  };

  const handlePasteImport = async () => {
    if (!pasteText.trim()) return;
    try {
      const res = await api.importNodesText(pasteText, pasteCountry);
      setMsg(`+${res.imported} (skip ${res.skipped})`);
      setPasteText('');
      setPasteOpen(false);
      await refreshData();
    } catch (err) {
      setMsg((err as Error).message);
    }
  };

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
      <ThemedPanel
        title={t.nodes.addNodeTitle}
        right={
          <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
            <input ref={fileRef} type="file" accept=".json" hidden onChange={handleImportFile} />
            <button className="btn" onClick={() => fileRef.current?.click()}>
              <Upload size={13} /> {t.nodes.importJson}
            </button>
            <button className="btn" onClick={() => setPasteOpen(true)}>
              <ClipboardPaste size={13} /> {t.nodes.importTextBtn}
            </button>
            <button
              className="btn primary"
              onClick={async () => {
                setMsg('Probing...');
                await api.probeAllNodes();
                await refreshData();
                setMsg('OK ✓');
              }}
            >
              <RefreshCw size={13} /> {t.nodes.probeAll}
            </button>
          </div>
        }
      >
        <form onSubmit={handleAdd} style={{ display: 'grid', gridTemplateColumns: 'repeat(4, 1fr)', gap: 8 }}>
          <input className="input" placeholder={t.nodes.labelPh} value={label} onChange={(e) => setLabel(e.target.value)} required />
          <select className="select" value={scheme} onChange={(e) => setScheme(e.target.value as 'http' | 'socks5h')}>
            <option value="http">HTTP / CONNECT</option>
            <option value="socks5h">SOCKS5h (DNS on node)</option>
          </select>
          <input className="input" placeholder={t.nodes.hostPh} value={host} onChange={(e) => setHost(e.target.value)} required />
          <input className="input" placeholder={t.nodes.portPh} value={port} onChange={(e) => setPort(e.target.value)} required />
          <input className="input" placeholder={t.nodes.userPh} value={username} onChange={(e) => setUsername(e.target.value)} />
          <input className="input" type="password" placeholder={t.nodes.passPh} value={password} onChange={(e) => setPassword(e.target.value)} />
          <input className="input" placeholder={t.nodes.countryPh} value={country} onChange={(e) => setCountry(e.target.value)} />
          <div style={{ display: 'flex', gap: 8 }}>
            <input className="input" placeholder={t.nodes.cityPh} value={city} onChange={(e) => setCity(e.target.value)} style={{ flex: 1 }} />
            <button className="btn primary" type="submit">
              <Plus size={13} /> {t.nodes.addBtn}
            </button>
          </div>
        </form>
        {msg && <div style={{ marginTop: 8, fontSize: 12, color: 'var(--primary)' }}>{msg}</div>}
      </ThemedPanel>

      <ThemedPanel title={`${t.nodes.configuredNodes} (${nodes.length})`}>
        <table style={{ width: '100%', borderCollapse: 'collapse', fontSize: 12 }}>
          <thead>
            <tr style={{ textAlign: 'left', color: 'var(--muted)', borderBottom: '1px solid var(--border)' }}>
              <th style={{ padding: 8 }}>{t.nodes.colLabel}</th>
              <th style={{ padding: 8 }}>{t.nodes.endpoint}</th>
              <th style={{ padding: 8 }}>{t.nodes.region}</th>
              <th style={{ padding: 8 }}>{t.nodes.status}</th>
              <th style={{ padding: 8 }}>{t.nodes.latency}</th>
              <th style={{ padding: 8 }}>{t.nodes.exitIp}</th>
              <th style={{ padding: 8 }}>{t.nodes.actions}</th>
            </tr>
          </thead>
          <tbody>
            {nodes.map((n) => (
              <tr key={n.id} style={{ borderBottom: '1px solid var(--border)' }}>
                <td style={{ padding: 8, fontWeight: 600 }}>{n.label}</td>
                <td className="tabular" style={{ padding: 8 }}>{n.scheme}://{n.host}:{n.port}</td>
                <td style={{ padding: 8 }}>{n.country} {n.city}</td>
                <td style={{ padding: 8, color: n.status === 'ONLINE' ? 'var(--accent)' : n.status === 'DEAD' ? 'var(--danger)' : 'var(--warning)' }}>
                  {n.status}
                </td>
                <td className="tabular" style={{ padding: 8 }}>{n.latency_ms != null ? `${n.latency_ms} ms` : '—'}</td>
                <td className="tabular" style={{ padding: 8 }}>{n.exit_ip_observed || '—'}</td>
                <td style={{ padding: 8, display: 'flex', gap: 6 }}>
                  <button
                    className="btn"
                    onClick={async () => {
                      await api.probeNode(n.id);
                      await refreshData();
                    }}
                  >
                    <RefreshCw size={12} /> {t.nodes.probe}
                  </button>
                  <button
                    className="btn"
                    onClick={async () => {
                      await api.deleteNode(n.id);
                      await refreshData();
                    }}
                  >
                    <Trash2 size={12} />
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </ThemedPanel>

      {/* Global Connection, Queue, Proxy & Cockpit Auto-Switch Policy */}
      {connDraft && (
        <ThemedPanel
          title={t.nodes.connectionSettingsTitle}
          right={
            <button
              className="btn primary"
              onClick={async () => {
                await saveConnectionSettings(connDraft);
                setMsg(t.nodes.savedConnectionMsg);
              }}
            >
              <Save size={13} /> {t.nodes.saveConnectionSettings}
            </button>
          }
        >
          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3, minmax(0, 1fr))', gap: 14, fontSize: 12 }}>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
              <label style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                <span style={{ color: 'var(--muted)', fontSize: 11 }}>{t.nodes.routingStrategy}</span>
                <select
                  className="select"
                  value={connDraft.routing_strategy}
                  onChange={(e) => setConnDraft({ ...connDraft, routing_strategy: e.target.value as ConnectionSettings['routing_strategy'] })}
                >
                  <option value="auto">auto</option>
                  <option value="quota_first">quota_first</option>
                  <option value="least_loaded">least_loaded</option>
                  <option value="round_robin">round_robin</option>
                  <option value="sticky_cage">sticky_cage</option>
                </select>
              </label>
              <label style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                <span style={{ color: 'var(--muted)', fontSize: 11 }}>{t.nodes.gatewayMode}</span>
                <select
                  className="select"
                  value={connDraft.gateway_mode}
                  onChange={(e) => setConnDraft({ ...connDraft, gateway_mode: e.target.value as ConnectionSettings['gateway_mode'] })}
                >
                  <option value="native">native</option>
                  <option value="official_first">official_first</option>
                  <option value="pool_only">pool_only</option>
                </select>
              </label>
              <label style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                <input
                  type="checkbox"
                  checked={connDraft.global_proxy_enabled}
                  onChange={(e) => setConnDraft({ ...connDraft, global_proxy_enabled: e.target.checked })}
                />
                {t.nodes.globalProxyEnabled}
              </label>
              <label style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                <span style={{ color: 'var(--muted)', fontSize: 11 }}>{t.nodes.globalProxyUrl}</span>
                <input
                  className="input"
                  placeholder="http://127.0.0.1:7890"
                  value={connDraft.global_proxy_url}
                  onChange={(e) => setConnDraft({ ...connDraft, global_proxy_url: e.target.value })}
                />
              </label>
              <label style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                <span style={{ color: 'var(--muted)', fontSize: 11 }}>{t.nodes.noProxyHosts}</span>
                <input
                  className="input"
                  value={connDraft.no_proxy_hosts}
                  onChange={(e) => setConnDraft({ ...connDraft, no_proxy_hosts: e.target.value })}
                />
              </label>
            </div>

            <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
              <label style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                <input
                  type="checkbox"
                  checked={connDraft.strict_fail_closed_default}
                  onChange={(e) => setConnDraft({ ...connDraft, strict_fail_closed_default: e.target.checked })}
                />
                {t.nodes.strictFailClosedDefault}
              </label>
              <label style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                <input
                  type="checkbox"
                  checked={connDraft.auto_failover_same_region}
                  onChange={(e) => setConnDraft({ ...connDraft, auto_failover_same_region: e.target.checked })}
                />
                {t.nodes.autoFailoverDefault}
              </label>
              <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8 }}>
                <label style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                  <span style={{ color: 'var(--muted)', fontSize: 11 }}>{t.nodes.maxQueueDepth}</span>
                  <input
                    type="number"
                    className="input"
                    value={connDraft.max_queue_depth}
                    onChange={(e) => setConnDraft({ ...connDraft, max_queue_depth: Number(e.target.value) || 64 })}
                  />
                </label>
                <label style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                  <span style={{ color: 'var(--muted)', fontSize: 11 }}>{t.nodes.queueTimeoutMs}</span>
                  <input
                    type="number"
                    className="input"
                    value={connDraft.queue_wait_timeout_ms}
                    onChange={(e) => setConnDraft({ ...connDraft, queue_wait_timeout_ms: Number(e.target.value) || 30000 })}
                  />
                </label>
                <label style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                  <span style={{ color: 'var(--muted)', fontSize: 11 }}>{t.nodes.connectTimeoutSecs}</span>
                  <input
                    type="number"
                    className="input"
                    value={connDraft.connect_timeout_secs}
                    onChange={(e) => setConnDraft({ ...connDraft, connect_timeout_secs: Number(e.target.value) || 12 })}
                  />
                </label>
                <label style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                  <span style={{ color: 'var(--muted)', fontSize: 11 }}>{t.nodes.requestTimeoutSecs}</span>
                  <input
                    type="number"
                    className="input"
                    value={connDraft.request_timeout_secs}
                    onChange={(e) => setConnDraft({ ...connDraft, request_timeout_secs: Number(e.target.value) || 120 })}
                  />
                </label>
              </div>
              <label style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                <input
                  type="checkbox"
                  checked={connDraft.session_affinity_enabled}
                  onChange={(e) => setConnDraft({ ...connDraft, session_affinity_enabled: e.target.checked })}
                />
                {t.nodes.sessionAffinity}
              </label>
              <label style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                <span style={{ color: 'var(--muted)', fontSize: 11 }}>{t.nodes.sessionAffinityTtl}</span>
                <input
                  type="number"
                  className="input"
                  style={{ width: 90 }}
                  value={connDraft.session_affinity_ttl_mins}
                  onChange={(e) => setConnDraft({ ...connDraft, session_affinity_ttl_mins: Number(e.target.value) || 60 })}
                />
              </label>
            </div>

            <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
              <label style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                <input
                  type="checkbox"
                  checked={connDraft.auto_switch_enabled}
                  onChange={(e) => setConnDraft({ ...connDraft, auto_switch_enabled: e.target.checked })}
                />
                {t.nodes.autoSwitchEnabled}
              </label>
              <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8 }}>
                <label style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                  <span style={{ color: 'var(--muted)', fontSize: 11 }}>{t.nodes.autoSwitch5h}</span>
                  <input
                    type="number"
                    className="input"
                    value={connDraft.auto_switch_5h_threshold_pct}
                    onChange={(e) => setConnDraft({ ...connDraft, auto_switch_5h_threshold_pct: Number(e.target.value) || 5 })}
                  />
                </label>
                <label style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                  <span style={{ color: 'var(--muted)', fontSize: 11 }}>{t.nodes.autoSwitchWeekly}</span>
                  <input
                    type="number"
                    className="input"
                    value={connDraft.auto_switch_weekly_threshold_pct}
                    onChange={(e) => setConnDraft({ ...connDraft, auto_switch_weekly_threshold_pct: Number(e.target.value) || 5 })}
                  />
                </label>
              </div>
              <label style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                <input
                  type="checkbox"
                  checked={connDraft.restrict_free_accounts}
                  onChange={(e) => setConnDraft({ ...connDraft, restrict_free_accounts: e.target.checked })}
                />
                {t.nodes.restrictFree}
              </label>
              <label style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                <input
                  type="checkbox"
                  checked={connDraft.disable_cooling}
                  onChange={(e) => setConnDraft({ ...connDraft, disable_cooling: e.target.checked })}
                />
                {t.nodes.disableCooling}
              </label>
              <label style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                <input
                  type="checkbox"
                  checked={connDraft.codex_auto_sync_cli_auth}
                  onChange={(e) => setConnDraft({ ...connDraft, codex_auto_sync_cli_auth: e.target.checked })}
                />
                {t.nodes.autoSyncCli}
              </label>
              <label style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                <span style={{ color: 'var(--muted)', fontSize: 11 }}>{t.nodes.openaiApiBase}</span>
                <input
                  className="input"
                  value={connDraft.openai_api_base}
                  onChange={(e) => setConnDraft({ ...connDraft, openai_api_base: e.target.value })}
                />
              </label>
              <label style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                <span style={{ color: 'var(--muted)', fontSize: 11 }}>{t.nodes.codexBackendBase}</span>
                <input
                  className="input"
                  value={connDraft.codex_backend_base}
                  onChange={(e) => setConnDraft({ ...connDraft, codex_backend_base: e.target.value })}
                />
              </label>
            </div>
          </div>
        </ThemedPanel>
      )}

      {/* Batch Paste Proxy URIs Modal */}
      {pasteOpen && createPortal(
        <div
          onClick={() => setPasteOpen(false)}
          style={{ position: 'fixed', inset: 0, background: 'rgba(0,0,0,0.65)', display: 'grid', placeItems: 'center', zIndex: 120 }}
        >
          <div className="cage-card" style={{ maxWidth: 560, width: '92%' }} onClick={(e) => e.stopPropagation()}>
            <h3 style={{ margin: '0 0 8px', fontSize: 15 }}>{t.nodes.pasteModalTitle}</h3>
            <p style={{ margin: '0 0 10px', fontSize: 12, color: 'var(--muted)' }}>{t.nodes.pasteHint}</p>
            <div style={{ display: 'flex', gap: 8, marginBottom: 8 }}>
              <input
                className="input"
                placeholder={t.nodes.countryPh}
                value={pasteCountry}
                onChange={(e) => setPasteCountry(e.target.value.toUpperCase())}
                style={{ width: 120 }}
              />
            </div>
            <textarea
              className="input tabular"
              rows={7}
              placeholder="socks5h://user:pass@1.2.3.4:1080"
              value={pasteText}
              onChange={(e) => setPasteText(e.target.value)}
              style={{ width: '100%', fontFamily: 'var(--font-mono)', fontSize: 11 }}
            />
            <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8, marginTop: 10 }}>
              <button className="btn" onClick={() => setPasteOpen(false)}>{t.accounts.cancel}</button>
              <button className="btn primary" disabled={!pasteText.trim()} onClick={() => void handlePasteImport()}>
                {t.nodes.importLinesBtn}
              </button>
            </div>
          </div>
        </div>,
        document.body,
      )}
    </div>
  );
};
