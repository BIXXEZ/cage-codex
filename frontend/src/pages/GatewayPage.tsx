import React, { useEffect, useState } from 'react';
import { Copy, Key, Plus } from 'lucide-react';
import { api } from '../api';
import { ThemedPanel } from '../components/ThemedPanel';
import { useT } from '../i18n/translations';
import { useCageStore } from '../store/useCageStore';
import type { GatewayClient } from '../types';

export const GatewayPage: React.FC = () => {
  const t = useT();
  const overview = useCageStore((s) => s.overview);
  const [masterKey, setMasterKey] = useState<string>('');
  const [showMaster, setShowMaster] = useState(false);
  const [copied, setCopied] = useState(false);
  const [clients, setClients] = useState<GatewayClient[]>([]);
  const [newName, setNewName] = useState('');
  const [createdKey, setCreatedKey] = useState<string | null>(null);

  const load = async () => {
    const [mk, cls] = await Promise.all([api.getGatewayMasterKey(), api.listGatewayClients()]);
    setMasterKey(mk.api_key);
    setClients(cls);
  };

  useEffect(() => {
    void load();
  }, []);

  const sc = overview?.scheduler;
  const baseUrl = `${window.location.origin}/v1`;

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
      <ThemedPanel title={t.gateway.endpointTitle}>
        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12, fontSize: 12 }}>
          <div style={{ padding: 10, background: 'var(--surface-alt)', borderRadius: 'var(--radius)', border: '1px solid var(--border)' }}>
            <div style={{ color: 'var(--muted)', fontSize: 11 }}>{t.gateway.baseUrlLabel}</div>
            <div className="tabular" style={{ fontSize: 15, fontWeight: 700, marginTop: 4 }}>{baseUrl}</div>
            <div style={{ color: 'var(--muted)', fontSize: 11, marginTop: 6 }}>
              <code>/v1/models</code> · <code>/v1/responses</code> · <code>/v1/chat/completions</code>
            </div>
          </div>

          <div style={{ padding: 10, background: 'var(--surface-alt)', borderRadius: 'var(--radius)', border: '1px solid var(--border)' }}>
            <div style={{ color: 'var(--muted)', fontSize: 11 }}>{t.gateway.masterKeyLabel}</div>
            <div style={{ display: 'flex', gap: 8, alignItems: 'center', marginTop: 6 }}>
              <code className="tabular" style={{ flex: 1, overflow: 'hidden', textOverflow: 'ellipsis' }}>
                {showMaster ? masterKey : `${masterKey.slice(0, 12)}••••••••••••••••`}
              </code>
              <button className="btn" onClick={() => setShowMaster(!showMaster)}>
                {showMaster ? t.gateway.hide : t.gateway.reveal}
              </button>
              <button
                className="btn primary"
                onClick={() => {
                  void navigator.clipboard.writeText(masterKey);
                  setCopied(true);
                  setTimeout(() => setCopied(false), 1800);
                }}
              >
                <Copy size={12} /> {copied ? t.gateway.copied : t.gateway.copy}
              </button>
            </div>
          </div>
        </div>
      </ThemedPanel>

      <ThemedPanel title={t.gateway.schedulerTitle}>
        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(7, 1fr)', gap: 8, textAlign: 'center' }}>
          {[
            ['READY', sc?.ready_count ?? 0, 'var(--accent)'],
            ['ACTIVE', sc?.active_count ?? 0, 'var(--primary)'],
            ['RATE_LIMITED', sc?.rate_limited_count ?? 0, 'var(--warning)'],
            ['COOLDOWN', sc?.cooldown_count ?? 0, 'var(--warning)'],
            ['AUTH_REQ', sc?.auth_required_count ?? 0, 'var(--danger)'],
            ['OFFLINE', sc?.offline_count ?? 0, 'var(--muted)'],
            ['ERROR', sc?.error_count ?? 0, 'var(--danger)'],
          ].map(([name, val, col]) => (
            <div key={String(name)} style={{ padding: 10, background: 'var(--surface-alt)', border: '1px solid var(--border)', borderRadius: 'var(--radius)' }}>
              <div style={{ fontSize: 10, color: 'var(--muted)' }}>{name}</div>
              <div className="tabular" style={{ fontSize: 20, fontWeight: 700, color: String(col) }}>{val}</div>
            </div>
          ))}
        </div>
      </ThemedPanel>

      <ThemedPanel title={t.gateway.clientsTitle}>
        <div style={{ display: 'flex', gap: 8, marginBottom: 12 }}>
          <input
            className="input"
            placeholder={t.gateway.clientPlaceholder}
            value={newName}
            onChange={(e) => setNewName(e.target.value)}
            style={{ flex: 1 }}
          />
          <button
            className="btn primary"
            disabled={!newName.trim()}
            onClick={async () => {
              const res = await api.createGatewayClient(newName.trim(), []);
              setCreatedKey(res.api_key);
              setNewName('');
              await load();
            }}
          >
            <Plus size={13} /> {t.gateway.issueKey}
          </button>
        </div>

        {createdKey && (
          <div style={{ padding: 10, marginBottom: 10, border: '1px solid var(--accent)', borderRadius: 'var(--radius)', fontSize: 12 }}>
            <Key size={13} /> {t.gateway.newKeyNotice}: <code className="tabular">{createdKey}</code>
          </div>
        )}

        <table style={{ width: '100%', borderCollapse: 'collapse', fontSize: 12 }}>
          <thead>
            <tr style={{ textAlign: 'left', color: 'var(--muted)', borderBottom: '1px solid var(--border)' }}>
              <th style={{ padding: 8 }}>{t.gateway.name}</th>
              <th style={{ padding: 8 }}>{t.gateway.prefix}</th>
              <th style={{ padding: 8 }}>{t.gateway.enabled}</th>
              <th style={{ padding: 8 }}>{t.gateway.lastUsed}</th>
            </tr>
          </thead>
          <tbody>
            {clients.map((c) => (
              <tr key={c.id} style={{ borderBottom: '1px solid var(--border)' }}>
                <td style={{ padding: 8 }}>{c.name}</td>
                <td className="tabular" style={{ padding: 8 }}>{c.key_prefix}•••</td>
                <td style={{ padding: 8 }}>{c.enabled ? t.gateway.yes : t.gateway.no}</td>
                <td className="tabular" style={{ padding: 8 }}>{c.last_used_at || t.gateway.never}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </ThemedPanel>
    </div>
  );
};
