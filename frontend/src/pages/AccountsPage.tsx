import React, { useEffect, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import {
  Activity,
  CheckCircle2,
  Download,
  ExternalLink,
  FileJson,
  Globe,
  KeyRound,
  Lock,
  LogIn,
  Play,
  Plus,
  RefreshCw,
  Save,
  Settings2,
  ShieldCheck,
  Square,
  Terminal,
  Trash2,
  Upload,
  X,
  Zap,
} from 'lucide-react';
import { api } from '../api';
import { ThemedPanel } from '../components/ThemedPanel';
import { useT } from '../i18n/translations';
import { useCageStore } from '../store/useCageStore';
import type { CageProfile, CodexBinding, ProfileEnvConfig } from '../types';

const REGION_PRESETS: Record<string, { lang: string; languages: string[]; timezone: string }> = {
  US: { lang: 'en-US', languages: ['en-US', 'en'], timezone: 'America/New_York' },
  DE: { lang: 'de-DE', languages: ['de-DE', 'de', 'en-US', 'en'], timezone: 'Europe/Berlin' },
  NL: { lang: 'nl-NL', languages: ['nl-NL', 'nl', 'en-US', 'en'], timezone: 'Europe/Amsterdam' },
  GB: { lang: 'en-GB', languages: ['en-GB', 'en-US', 'en'], timezone: 'Europe/London' },
  FR: { lang: 'fr-FR', languages: ['fr-FR', 'fr', 'en-US', 'en'], timezone: 'Europe/Paris' },
  CH: { lang: 'de-CH', languages: ['de-CH', 'de', 'fr-CH', 'en'], timezone: 'Europe/Zurich' },
  CA: { lang: 'en-CA', languages: ['en-CA', 'en-US', 'en'], timezone: 'America/Toronto' },
  SE: { lang: 'sv-SE', languages: ['sv-SE', 'sv', 'en-US', 'en'], timezone: 'Europe/Stockholm' },
  PL: { lang: 'pl-PL', languages: ['pl-PL', 'pl', 'en-US', 'en'], timezone: 'Europe/Warsaw' },
  JP: { lang: 'ja-JP', languages: ['ja-JP', 'ja', 'en-US', 'en'], timezone: 'Asia/Tokyo' },
  SG: { lang: 'en-SG', languages: ['en-SG', 'en-US', 'en'], timezone: 'Asia/Singapore' },
  AU: { lang: 'en-AU', languages: ['en-AU', 'en-US', 'en'], timezone: 'Australia/Sydney' },
  FI: { lang: 'fi-FI', languages: ['fi-FI', 'fi', 'en-US', 'en'], timezone: 'Europe/Helsinki' },
  RU: { lang: 'ru-RU', languages: ['ru-RU', 'ru', 'en-US', 'en'], timezone: 'Europe/Moscow' },
  KZ: { lang: 'ru-KZ', languages: ['ru-KZ', 'ru', 'kk-KZ', 'en'], timezone: 'Asia/Almaty' },
  TR: { lang: 'tr-TR', languages: ['tr-TR', 'tr', 'en-US', 'en'], timezone: 'Europe/Istanbul' },
  AE: { lang: 'en-AE', languages: ['en-AE', 'ar-AE', 'en-US', 'en'], timezone: 'Asia/Dubai' },
  BR: { lang: 'pt-BR', languages: ['pt-BR', 'pt', 'en-US', 'en'], timezone: 'America/Sao_Paulo' },
};

function deriveLanguages(lang: string): string[] {
  const base = lang.split('-')[0];
  return Array.from(new Set([lang, base, 'en-US', 'en'].filter(Boolean)));
}

function formatResetCountdown(iso: string | null | undefined, nowMs: number): string {
  if (!iso) return '—';
  const diff = Math.floor((Date.parse(iso) - nowMs) / 1000);
  if (!Number.isFinite(diff) || diff <= 0) return '—';
  const h = Math.floor(diff / 3600);
  const m = Math.floor((diff % 3600) / 60);
  return `${h}h ${String(m).padStart(2, '0')}m`;
}

const CageHoodMiniIcon: React.FC = () => (
  <svg width="20" height="20" viewBox="0 0 24 24" fill="none" style={{ flexShrink: 0 }}>
    <rect x="2" y="2" width="20" height="20" rx="5" fill="#0d1734" stroke="var(--primary)" strokeWidth="1.4" />
    <path
      d="M7.5 16.5c-1.4 0-2.5-1.1-2.5-2.4 0-1 .7-1.9 1.6-2.3.1-1.6 1.4-2.8 3-2.8.5 0 1 .1 1.4.4.6-1 1.6-1.6 2.8-1.6 1.8 0 3.2 1.4 3.2 3.2 0 .3 0 .6-.1.8 1.1.4 1.9 1.4 1.9 2.6 0 1.5-1.2 2.7-2.8 2.7H7.5z"
      fill="#5d84ff"
    />
    <path d="M8.8 12.2l1.6 1.1-1.6 1.1M11.6 14.4h2.5" stroke="#74faff" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" />
    <line x1="6.5" y1="3.5" x2="6.5" y2="20.5" stroke="#d9ebff" strokeWidth="1.3" opacity="0.9" />
    <line x1="12" y1="3.5" x2="12" y2="20.5" stroke="#d9ebff" strokeWidth="1.3" opacity="0.9" />
    <line x1="17.5" y1="3.5" x2="17.5" y2="20.5" stroke="#d9ebff" strokeWidth="1.3" opacity="0.9" />
  </svg>
);

interface TileItem {
  key: string;
  profile: CageProfile;
  binding: CodexBinding | null;
  isCaged: boolean;
}

export const AccountsPage: React.FC = () => {
  const t = useT();
  const overview = useCageStore((s) => s.overview);
  const localCliStatus = useCageStore((s) => s.localCliStatus);
  const privacy = useCageStore((s) => s.uiSettings.privacy_mode);
  const refreshData = useCageStore((s) => s.refreshData);
  const selectedAccountId = useCageStore((s) => s.selectedAccountId);

  const profiles = overview?.profiles || [];
  const nodes = overview?.nodes || [];
  const bindings = overview?.bindings || [];
  const quotas = useMemo(
    () => new Map((overview?.quotas || []).map((q) => [q.binding_id, q])),
    [overview],
  );
  const diagnostics = overview?.diagnostics || [];

  const [nowMs, setNowMs] = useState(() => Date.now());
  useEffect(() => {
    const id = setInterval(() => setNowMs(Date.now()), 5000);
    return () => clearInterval(id);
  }, []);

  const [busyMsg, setBusyMsg] = useState<string | null>(null);
  const [errMsg, setErrMsg] = useState<string | null>(null);

  // Unified filters
  const [search, setSearch] = useState('');
  const [kindFilter, setKindFilter] = useState<'all' | 'caged' | 'direct'>('all');
  const [planFilter, setPlanFilter] = useState('ALL');
  const [showAdvice, setShowAdvice] = useState(true);

  // Unified "+" Add Modal (Choice: Direct Browser OAuth / Import vs Create Cage)
  const [addOpen, setAddOpen] = useState(false);
  const [addChoice, setAddChoice] = useState<'direct' | 'cage'>('direct');

  // Direct flow states inside "+" modal
  const [directLabel, setDirectLabel] = useState('');
  const [directNodeId, setDirectNodeId] = useState('');
  const [pendingAuthUrl, setPendingAuthUrl] = useState<string | null>(null);
  const [showJsonImport, setShowJsonImport] = useState(false);
  const [importText, setImportText] = useState('');
  const [importCountry, setImportCountry] = useState('US');
  const importFileRef = useRef<HTMLInputElement | null>(null);

  // Cage creation states inside "+" modal
  const [newName, setNewName] = useState('');
  const [newCountry, setNewCountry] = useState('US');
  const [newNodeId, setNewNodeId] = useState('');
  const [newStrict, setNewStrict] = useState(true);

  // Detail Drawer/Modal for any tile (Cage / Direct / Diagnostics / Bindings)
  const [detailCageId, setDetailCageId] = useState<string | null>(null);
  const [editNodeId, setEditNodeId] = useState('');
  const [editBackups, setEditBackups] = useState<string[]>([]);
  const [editEnv, setEditEnv] = useState<ProfileEnvConfig | null>(null);
  const [apiKeyInput, setApiKeyInput] = useState('');
  const [apiKeyLabel, setApiKeyLabel] = useState('');
  const [oauthLabel, setOauthLabel] = useState('');
  const [codexEnvPreview, setCodexEnvPreview] = useState<string | null>(null);

  useEffect(() => {
    if (selectedAccountId) {
      const b = bindings.find((x) => x.id === selectedAccountId);
      if (b) setDetailCageId(b.cage_id);
      else if (profiles.some((p) => p.id === selectedAccountId)) {
        setDetailCageId(selectedAccountId);
      }
    }
  }, [selectedAccountId, bindings, profiles]);

  const detailProfile = profiles.find((p) => p.id === detailCageId) || null;
  const detailBindings = detailProfile ? bindings.filter((b) => b.cage_id === detailProfile.id) : [];
  const detailDiag = detailProfile
    ? diagnostics.find((d) => d.id === detailProfile.last_diag_id) ||
      diagnostics.find((d) => d.cage_id === detailProfile.id)
    : undefined;

  useEffect(() => {
    if (detailProfile) {
      setEditNodeId(detailProfile.primary_node_id || '');
      setEditBackups(detailProfile.backup_node_ids || []);
      setEditEnv(structuredClone(detailProfile.env_config));
      setCodexEnvPreview(null);
    }
  }, [detailProfile?.id, detailProfile?.primary_node_id]);

  const runAction = async (label: string, fn: () => Promise<void>) => {
    setBusyMsg(label);
    setErrMsg(null);
    try {
      await fn();
    } catch (e) {
      setErrMsg((e as Error).message);
    } finally {
      setBusyMsg(null);
      await refreshData();
    }
  };

  // Build unified square tiles list: every binding gets a tile + every cage with 0 bindings gets a tile
  const allTiles: TileItem[] = useMemo(() => {
    const profileMap = new Map(profiles.map((p) => [p.id, p]));
    const coveredCages = new Set<string>();
    const list: TileItem[] = [];

    for (const b of bindings) {
      const p = profileMap.get(b.cage_id);
      if (!p) continue;
      coveredCages.add(p.id);
      list.push({
        key: `bind_${b.id}`,
        profile: p,
        binding: b,
        isCaged: p.is_caged !== false,
      });
    }

    for (const p of profiles) {
      if (!coveredCages.has(p.id)) {
        list.push({
          key: `cage_${p.id}`,
          profile: p,
          binding: null,
          isCaged: p.is_caged !== false,
        });
      }
    }

    return list;
  }, [profiles, bindings]);

  const filteredTiles = useMemo(() => {
    return allTiles.filter((item) => {
      if (kindFilter === 'caged' && !item.isCaged) return false;
      if (kindFilter === 'direct' && item.isCaged) return false;
      if (planFilter !== 'ALL') {
        const plan = item.binding?.plan || 'Cage';
        if (plan.toLowerCase() !== planFilter.toLowerCase()) return false;
      }
      if (search.trim()) {
        const q = search.trim().toLowerCase();
        const nodeLabel = nodes.find((n) => n.id === item.profile.primary_node_id)?.label || '';
        const hay = `${item.profile.display_name} ${item.profile.slug} ${item.binding?.account_label || ''} ${item.binding?.email || ''} ${item.profile.env_config.country} ${nodeLabel}`.toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });
  }, [allTiles, kindFilter, planFilter, search, nodes]);

  const pollOAuthUntilDone = async (flowId: string, waitMsg: string) => {
    setBusyMsg(waitMsg);
    for (let i = 0; i < 120; i++) {
      await new Promise((r) => setTimeout(r, 1500));
      const st = await api.pollOAuth(flowId);
      if (st.state === 'completed') return;
      if (st.state === 'failed') throw new Error(st.error || 'OAuth failed');
    }
    throw new Error('OAuth timeout (5m)');
  };

  const handleStartDirectOAuth = async () => {
    setPendingAuthUrl(null);
    await runAction(t.accounts.openingBrowser, async () => {
      const flow = await api.startDirectOAuth({
        account_label: directLabel.trim() || undefined,
        node_id: directNodeId || null,
        pool_eligible: true,
        open_system_browser: true,
      });
      setPendingAuthUrl(flow.auth_url);
      try {
        await pollOAuthUntilDone(flow.flow_id, t.accounts.openingBrowser);
        setDirectLabel('');
        setPendingAuthUrl(null);
        setAddOpen(false);
      } finally {
        setPendingAuthUrl(null);
      }
    });
  };

  const handleCreateCage = async (andOAuth: boolean) => {
    if (!newName.trim()) return;
    const selectedNode = nodes.find((n) => n.id === newNodeId);
    const matchesNodeCountry =
      !!selectedNode && selectedNode.country.toUpperCase() === newCountry.toUpperCase();
    const reg = REGION_PRESETS[newCountry.toUpperCase()] || REGION_PRESETS.US;
    const lang = matchesNodeCountry ? selectedNode.lang_expected : reg.lang;
    const timezone = matchesNodeCountry ? selectedNode.timezone_expected : reg.timezone;
    const languages = matchesNodeCountry ? deriveLanguages(lang) : reg.languages;

    const env_config: ProfileEnvConfig = {
      country: newCountry.toUpperCase(),
      lang,
      languages,
      timezone,
      window_width: 1280,
      window_height: 900,
      device_scale_factor: 1,
      user_agent_override: null,
      platform_override: null,
      auto_failover_same_region: false,
      open_diagnostics_on_launch: true,
      strict_fail_closed: newStrict,
      custom_browser_bin: null,
    };

    await runAction('Creating cage...', async () => {
      const created = await api.createProfile({
        display_name: newName.trim(),
        primary_node_id: newNodeId || null,
        env_config,
        inherit_node_env: matchesNodeCountry,
        is_caged: true,
      });
      setNewName('');
      setAddOpen(false);
      setDetailCageId(created.id);
      if (andOAuth) {
        const flow = await api.startOAuth(created.id, created.display_name, true);
        await pollOAuthUntilDone(flow.flow_id, `OAuth in cage ${created.slug}...`);
      }
    });
  };

  const handleBatchOrSingleImport = async () => {
    if (!importText.trim()) return;
    await runAction('Importing JSON...', async () => {
      const parsed = JSON.parse(importText);
      const list = Array.isArray(parsed)
        ? parsed
        : Array.isArray(parsed?.accounts)
          ? parsed.accounts
          : null;
      if (list) {
        await api.batchImportAccounts({
          accounts: list,
          default_country: importCountry,
          default_node_id: directNodeId || undefined,
          pool_eligible: true,
        });
      } else {
        await api.importAuthJson({
          auth_json: parsed,
          country: importCountry,
          node_id: directNodeId || undefined,
          pool_eligible: true,
          create_profile_if_missing: true,
          is_caged: false,
        });
      }
      setImportText('');
      setShowJsonImport(false);
      setAddOpen(false);
    });
  };

  const handleTileNodeChange = (profile: CageProfile, nextNodeId: string) => {
    void runAction('Assigning node...', async () => {
      await api.updateProfile(profile.id, {
        primary_node_id: nextNodeId || null,
        inherit_node_env: !!nextNodeId,
      });
    });
  };

  const stateColor = (state: CodexBinding['scheduler_state']) => {
    switch (state) {
      case 'READY':
      case 'ACTIVE':
        return 'var(--accent)';
      case 'RATE_LIMITED':
      case 'COOLDOWN':
        return 'var(--warning)';
      default:
        return 'var(--danger)';
    }
  };

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
      {/* Unified Cockpit Toolbar (no split sub-tabs!) */}
      <div
        className="cage-card"
        style={{
          display: 'flex',
          justifyContent: 'space-between',
          alignItems: 'center',
          flexWrap: 'wrap',
          gap: 10,
          padding: '10px 14px',
        }}
      >
        <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
          <input
            className="input"
            placeholder={t.accounts.searchPlaceholder}
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            style={{ width: 200 }}
          />
          <div style={{ display: 'inline-flex', border: '1px solid var(--border)', borderRadius: 'var(--radius)', overflow: 'hidden' }}>
            {([
              ['all', t.accounts.filterAll],
              ['caged', t.accounts.filterCaged],
              ['direct', t.accounts.filterDirect],
            ] as const).map(([k, lbl]) => (
              <button
                key={k}
                className={`btn ${kindFilter === k ? 'primary' : ''}`}
                style={{ border: 'none', borderRadius: 0, padding: '5px 10px', fontSize: 11 }}
                onClick={() => setKindFilter(k)}
              >
                {lbl}
              </button>
            ))}
          </div>
          <select className="select" value={planFilter} onChange={(e) => setPlanFilter(e.target.value)}>
            <option value="ALL">{t.accounts.allPlans}</option>
            {['Pro', 'Plus', 'Team', 'Free', 'API', 'Cage'].map((pl) => (
              <option key={pl} value={pl}>{pl}</option>
            ))}
          </select>
        </div>

        <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
          {/* Compact Host CLI badge (replaces huge banner) */}
          <div
            title={localCliStatus?.auth_json_path || '~/.codex/auth.json'}
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 6,
              padding: '4px 9px',
              borderRadius: 'var(--radius)',
              border: '1px solid var(--border)',
              background: 'var(--surface-alt)',
              fontSize: 11,
            }}
          >
            <Terminal size={12} color="var(--primary)" />
            <span>
              CLI:{' '}
              <b>
                {localCliStatus?.exists
                  ? (privacy ? '••••••' : (localCliStatus.email || localCliStatus.chatgpt_account_id || 'API'))
                  : 'none'}
              </b>
            </span>
            {localCliStatus?.plan && (
              <span style={{ opacity: 0.75 }}>({localCliStatus.plan})</span>
            )}
            {localCliStatus?.exists && !localCliStatus.matched_binding_id && (
              <button
                className="btn"
                style={{ padding: '1px 6px', fontSize: 10 }}
                disabled={!!busyMsg}
                onClick={() => void runAction(t.accounts.importFromCli, async () => { await api.importLocalCli(); })}
              >
                <Download size={10} /> ~/.codex
              </button>
            )}
          </div>

          <button
            className="btn"
            disabled={!!busyMsg || bindings.length === 0}
            onClick={() => void runAction(t.accounts.checkAllQuotas, async () => { await api.checkAllQuotas(); })}
          >
            <RefreshCw size={13} /> {t.accounts.checkAllQuotas}
          </button>

          <a className="btn" href="/api/codex/export-accounts" download="cage-codex-accounts.json" style={{ textDecoration: 'none' }}>
            <Upload size={13} /> {t.accounts.exportSummary}
          </a>

          {/* Single main "+" button */}
          <button
            className="btn primary"
            onClick={() => {
              setAddChoice('direct');
              setShowJsonImport(false);
              setAddOpen(true);
            }}
          >
            <Plus size={14} /> {t.accounts.addAccountBtn}
          </button>
        </div>
      </div>

      {/* Subtle collapsible advice bar on Direct vs Cage */}
      {showAdvice && (
        <div
          className="cage-card"
          style={{
            padding: '8px 12px',
            fontSize: 11,
            color: 'var(--muted)',
            display: 'flex',
            justifyContent: 'space-between',
            alignItems: 'center',
            gap: 10,
            borderColor: 'var(--border)',
          }}
        >
          <span>{t.accounts.adviceBanner}</span>
          <button
            className="btn"
            style={{ padding: '2px 6px', fontSize: 10, flexShrink: 0 }}
            onClick={() => setShowAdvice(false)}
          >
            <X size={11} />
          </button>
        </div>
      )}

      {busyMsg && <div className="cage-card" style={{ borderColor: 'var(--primary)', fontSize: 12 }}>{busyMsg}</div>}
      {errMsg && <div className="cage-card" style={{ borderColor: 'var(--danger)', color: 'var(--danger)', fontSize: 12 }}>{errMsg}</div>}

      {/* Unified Cockpit Square Tiles Grid */}
      {filteredTiles.length === 0 ? (
        <ThemedPanel title={t.nav.accounts}>
          <div style={{ padding: 28, textAlign: 'center', display: 'flex', flexDirection: 'column', gap: 12, alignItems: 'center' }}>
            <div style={{ color: 'var(--muted)', fontSize: 13 }}>{t.accountsTable.empty}</div>
            <button className="btn primary" onClick={() => setAddOpen(true)}>
              <Plus size={14} /> {t.accounts.addAccountBtn}
            </button>
          </div>
        </ThemedPanel>
      ) : (
        <div className="accounts-tile-grid">
          {filteredTiles.map((item, idx) => {
            const { profile, binding, isCaged } = item;
            const node = nodes.find((n) => n.id === profile.primary_node_id);
            const q = binding ? quotas.get(binding.id) : undefined;
            const rem5 = q?.window_5h_used_pct != null ? Math.max(0, Math.min(100, 100 - q.window_5h_used_pct)) : null;
            const rem7 = q?.window_7d_used_pct != null ? Math.max(0, Math.min(100, 100 - q.window_7d_used_pct)) : null;
            const isCliActive = binding ? localCliStatus?.matched_binding_id === binding.id : false;

            const titleText = binding
              ? (privacy ? `${t.accountsTable.maskedPrefix} #${String(idx + 1).padStart(3, '0')}` : (binding.email || binding.account_label))
              : profile.display_name;

            return (
              <div
                key={item.key}
                className={`account-tile ${isCaged ? 'is-caged' : 'is-direct'} ${isCliActive ? 'is-cli-active' : ''}`}
              >
                {isCaged && <div className="cage-side-rails" />}

                {/* Tile Top Header: Caged Hood with Jail Bars OR Clean Direct Header */}
                {isCaged ? (
                  <div className="cage-bars-hood">
                    <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                      <CageHoodMiniIcon />
                      <span style={{ fontSize: 10, fontWeight: 800, letterSpacing: '0.06em' }}>
                        {t.accounts.badgeInCage}
                      </span>
                    </div>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 6, fontSize: 10 }}>
                      <span
                        style={{
                          padding: '1px 6px',
                          borderRadius: 4,
                          border: '1px solid currentColor',
                          fontWeight: 700,
                          color: profile.runtime_status === 'RUNNING' ? 'var(--accent)' : 'inherit',
                        }}
                      >
                        {profile.runtime_status}
                      </span>
                      <span style={{ opacity: 0.85 }}>{profile.session_status}</span>
                    </div>
                  </div>
                ) : (
                  <div className="direct-tile-head">
                    <span style={{ display: 'inline-flex', alignItems: 'center', gap: 5, fontSize: 10, fontWeight: 700, color: 'var(--muted)' }}>
                      <Globe size={12} color="var(--primary)" /> {t.accounts.badgeDirect}
                    </span>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 6, fontSize: 11 }}>
                      {binding && (
                        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}>
                          <span style={{ width: 6, height: 6, borderRadius: '50%', background: stateColor(binding.scheduler_state) }} />
                          <span>{binding.scheduler_state}</span>
                        </span>
                      )}
                    </div>
                  </div>
                )}

                {/* Identity Row */}
                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start', gap: 6 }}>
                  <div style={{ minWidth: 0 }}>
                    <div
                      style={{
                        fontWeight: 700,
                        fontSize: 13,
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                      }}
                      title={titleText}
                    >
                      {titleText}
                    </div>
                    <div className="tabular" style={{ fontSize: 10, color: 'var(--muted)', marginTop: 2 }}>
                      {profile.env_config.country} · {profile.env_config.timezone} · {profile.env_config.lang}
                    </div>
                  </div>
                  <div style={{ display: 'flex', gap: 4, alignItems: 'center', flexShrink: 0 }}>
                    <span style={{ padding: '1px 6px', border: '1px solid var(--border)', borderRadius: 'var(--radius)', fontSize: 10, fontWeight: 600 }}>
                      {binding?.plan || 'Cage'}
                    </span>
                    {isCliActive && (
                      <span style={{ color: 'var(--accent)', fontSize: 10, fontWeight: 700, display: 'inline-flex', alignItems: 'center', gap: 2 }}>
                        <CheckCircle2 size={11} /> CLI
                      </span>
                    )}
                  </div>
                </div>

                {/* Per-Tile Proxy Node / Country Selector */}
                <label style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
                  <span style={{ fontSize: 10, color: 'var(--muted)', display: 'flex', justifyContent: 'space-between' }}>
                    <span>{t.accounts.nodeLabel}</span>
                    {node?.exit_ip_observed && (
                      <span className="tabular">{node.exit_ip_observed}</span>
                    )}
                  </span>
                  <select
                    className="select"
                    style={{ padding: '4px 7px', fontSize: 11 }}
                    value={profile.primary_node_id || ''}
                    onChange={(e) => handleTileNodeChange(profile, e.target.value)}
                  >
                    <option value="">{t.accounts.directNoNode}</option>
                    {nodes.map((n) => (
                      <option key={n.id} value={n.id}>
                        {n.label} ({n.country}) · {n.status}
                      </option>
                    ))}
                  </select>
                </label>

                {/* Quota Bars OR Ready-in-Cage OAuth CTA */}
                {binding ? (
                  <div className="tabular" style={{ display: 'flex', flexDirection: 'column', gap: 6, flex: 1, justifyContent: 'center' }}>
                    <div>
                      <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 10, marginBottom: 2 }}>
                        <span>{t.accounts.quota5hLabel}: <b>{rem5 != null ? `${Math.round(rem5)}%` : '—'}</b></span>
                        <span style={{ color: 'var(--muted)' }}>{formatResetCountdown(q?.window_5h_reset_at, nowMs)}</span>
                      </div>
                      <div className="progress-track">
                        <div className="progress-fill" style={{ width: `${rem5 ?? 0}%` }} />
                      </div>
                    </div>
                    <div>
                      <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 10, marginBottom: 2 }}>
                        <span>{t.accounts.quotaWeekLabel}: <b>{rem7 != null ? `${Math.round(rem7)}%` : '—'}</b></span>
                        <span style={{ color: 'var(--muted)' }}>err {binding.fail_streak}</span>
                      </div>
                      <div className="progress-track">
                        <div className="progress-fill" style={{ width: `${rem7 ?? 0}%` }} />
                      </div>
                    </div>
                  </div>
                ) : (
                  <div style={{ flex: 1, display: 'flex', flexDirection: 'column', justifyContent: 'center', gap: 6, fontSize: 11, color: 'var(--muted)' }}>
                    <div>{t.accounts.noBindingYet}</div>
                    <div className="tabular" style={{ fontSize: 10 }}>
                      CDP {profile.cdp_port} · {(profile.disk_bytes / (1024 * 1024)).toFixed(1)} MB
                    </div>
                  </div>
                )}

                {/* Tile Quick Actions Footer */}
                <div style={{ display: 'flex', gap: 5, flexWrap: 'wrap', marginTop: 'auto', paddingTop: 4, borderTop: '1px solid var(--border)' }}>
                  {isCaged ? (
                    <>
                      {profile.runtime_status === 'RUNNING' ? (
                        <button
                          className="btn"
                          style={{ padding: '4px 8px', fontSize: 11 }}
                          onClick={() => void runAction('Stopping cage...', async () => { await api.stopProfile(profile.id); })}
                        >
                          <Square size={11} /> {t.accounts.stop}
                        </button>
                      ) : (
                        <button
                          className="btn primary"
                          style={{ padding: '4px 8px', fontSize: 11 }}
                          onClick={() => void runAction('Launching cage...', async () => { await api.launchProfile(profile.id); })}
                        >
                          <Play size={11} /> {t.accounts.launch}
                        </button>
                      )}
                      {!binding && (
                        <button
                          className="btn"
                          style={{ padding: '4px 8px', fontSize: 11 }}
                          onClick={() =>
                            void runAction('Codex OAuth in cage...', async () => {
                              const flow = await api.startOAuth(profile.id, profile.display_name, true);
                              await pollOAuthUntilDone(flow.flow_id, `OAuth in cage ${profile.slug}...`);
                            })
                          }
                        >
                          <LogIn size={11} /> OAuth
                        </button>
                      )}
                    </>
                  ) : (
                    <button
                      className="btn"
                      style={{ padding: '4px 8px', fontSize: 11 }}
                      onClick={() =>
                        void runAction('Moving into cage...', async () => {
                          await api.updateProfile(profile.id, { is_caged: true });
                        })
                      }
                    >
                      <Lock size={11} /> {t.accounts.upgradeToCage}
                    </button>
                  )}

                  {binding && (
                    <>
                      <button
                        className={`btn ${isCliActive ? '' : 'primary'}`}
                        style={{ padding: '4px 8px', fontSize: 11 }}
                        onClick={() => void runAction('Switching CLI...', async () => { await api.activateBindingCli(binding.id); })}
                      >
                        <Terminal size={11} /> CLI
                      </button>
                      <button
                        className="btn"
                        style={{ padding: '4px 8px', fontSize: 11 }}
                        onClick={() => void runAction(t.accounts.checkQuota, async () => { await api.checkBindingQuota(binding.id, false); })}
                      >
                        {t.accounts.checkQuota}
                      </button>
                      {!isCaged && (
                        <button
                          className="btn"
                          style={{ padding: '4px 8px', fontSize: 11 }}
                          onClick={() => void runAction(t.accounts.wakeupPing, async () => { await api.wakeupBinding(binding.id); })}
                        >
                          <Zap size={11} />
                        </button>
                      )}
                    </>
                  )}

                  <button
                    className="btn"
                    style={{ padding: '4px 8px', fontSize: 11, marginLeft: 'auto' }}
                    onClick={() => setDetailCageId(profile.id)}
                  >
                    <Settings2 size={11} /> {t.accounts.detailsBtn}
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      )}

      {/* Unified "+" Add Modal */}
      {addOpen && createPortal(
        <div
          onClick={() => setAddOpen(false)}
          style={{ position: 'fixed', inset: 0, background: 'rgba(0,0,0,0.68)', display: 'grid', placeItems: 'center', zIndex: 130, padding: 16 }}
        >
          <div className="cage-card" style={{ maxWidth: 740, width: '100%', maxHeight: '90vh', overflowY: 'auto' }} onClick={(e) => e.stopPropagation()}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 10 }}>
              <h3 style={{ margin: 0, fontSize: 15 }}>{t.accounts.addModalTitle}</h3>
              <button className="btn" style={{ padding: '4px 8px' }} onClick={() => setAddOpen(false)}>
                <X size={13} />
              </button>
            </div>
            {busyMsg && <div className="cage-card" style={{ borderColor: 'var(--primary)', fontSize: 12, marginBottom: 10 }}>{busyMsg}</div>}
            {errMsg && <div className="cage-card" style={{ borderColor: 'var(--danger)', color: 'var(--danger)', fontSize: 12, marginBottom: 10 }}>{errMsg}</div>}

            {/* Recommendation Banner */}
            <div
              style={{
                padding: '9px 12px',
                borderRadius: 'var(--radius)',
                border: '1px solid var(--primary)',
                background: 'var(--surface-alt)',
                fontSize: 12,
                marginBottom: 12,
              }}
            >
              {t.accounts.adviceBanner}
            </div>

            {/* Two-Choice Tabs */}
            <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10, marginBottom: 14 }}>
              <button
                type="button"
                className={`btn ${addChoice === 'direct' ? 'primary' : ''}`}
                style={{ padding: 12, flexDirection: 'column', alignItems: 'flex-start', textAlign: 'left', height: 'auto' }}
                onClick={() => setAddChoice('direct')}
              >
                <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6, fontWeight: 700, fontSize: 13 }}>
                  <Globe size={15} /> {t.accounts.choiceDirectTitle}
                </span>
                <span style={{ fontSize: 11, fontWeight: 400, opacity: 0.85, marginTop: 4 }}>
                  {t.accounts.choiceDirectDesc}
                </span>
              </button>
              <button
                type="button"
                className={`btn ${addChoice === 'cage' ? 'primary' : ''}`}
                style={{ padding: 12, flexDirection: 'column', alignItems: 'flex-start', textAlign: 'left', height: 'auto' }}
                onClick={() => setAddChoice('cage')}
              >
                <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6, fontWeight: 700, fontSize: 13 }}>
                  <ShieldCheck size={15} /> {t.accounts.choiceCageTitle}
                </span>
                <span style={{ fontSize: 11, fontWeight: 400, opacity: 0.85, marginTop: 4 }}>
                  {t.accounts.choiceCageDesc}
                </span>
              </button>
            </div>

            {/* OPTION 1: DIRECT ACCOUNT (DEFAULT BROWSER OAUTH OR IMPORT) */}
            {addChoice === 'direct' && (
              <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
                <div style={{ padding: 12, border: '1px solid var(--border)', borderRadius: 'var(--radius)', background: 'var(--surface-alt)', display: 'flex', flexDirection: 'column', gap: 8 }}>
                  <div style={{ fontWeight: 700, fontSize: 13 }}>{t.accounts.directBrowserLogin}</div>
                  <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8 }}>
                    <input
                      className="input"
                      placeholder={t.accounts.labelOptional}
                      value={directLabel}
                      onChange={(e) => setDirectLabel(e.target.value)}
                    />
                    <select className="select" value={directNodeId} onChange={(e) => setDirectNodeId(e.target.value)}>
                      <option value="">{t.accounts.directNoNode}</option>
                      {nodes.map((n) => (
                        <option key={n.id} value={n.id}>
                          {n.label} ({n.country})
                        </option>
                      ))}
                    </select>
                  </div>
                  <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                    <button
                      type="button"
                      className="btn primary"
                      disabled={!!busyMsg}
                      onClick={() => void handleStartDirectOAuth()}
                    >
                      <ExternalLink size={13} /> {t.accounts.directBrowserLogin}
                    </button>
                    <button
                      type="button"
                      className="btn"
                      disabled={!!busyMsg}
                      onClick={() =>
                        void runAction(t.accounts.importFromCli, async () => {
                          await api.importLocalCli({ node_id: directNodeId || undefined });
                          setAddOpen(false);
                        })
                      }
                    >
                      <Download size={13} /> {t.accounts.importFromCli}
                    </button>
                    <button
                      type="button"
                      className="btn"
                      onClick={() => setShowJsonImport(!showJsonImport)}
                    >
                      <FileJson size={13} /> {t.accounts.importAuthJson}
                    </button>
                  </div>

                  {pendingAuthUrl && (
                    <div style={{ fontSize: 11, color: 'var(--primary)', marginTop: 4 }}>
                      {t.accounts.directAuthUrlHint}{' '}
                      <a href={pendingAuthUrl} target="_blank" rel="noreferrer" style={{ color: 'var(--accent)', wordBreak: 'break-all' }}>
                        {pendingAuthUrl}
                      </a>
                    </div>
                  )}
                </div>

                {showJsonImport && (
                  <div style={{ padding: 12, border: '1px solid var(--border)', borderRadius: 'var(--radius)', background: 'var(--surface-alt)', display: 'flex', flexDirection: 'column', gap: 8 }}>
                    <div style={{ fontSize: 12, color: 'var(--muted)' }}>{t.accounts.importModalHint}</div>
                    <div style={{ display: 'flex', gap: 8 }}>
                      <select className="select" value={importCountry} onChange={(e) => setImportCountry(e.target.value)}>
                        {Object.keys(REGION_PRESETS).map((cc) => (
                          <option key={cc} value={cc}>{t.accounts.region}: {cc}</option>
                        ))}
                      </select>
                      <input
                        ref={importFileRef}
                        type="file"
                        accept=".json"
                        hidden
                        onChange={async (e) => {
                          const f = e.target.files?.[0];
                          if (f) setImportText(await f.text());
                          e.target.value = '';
                        }}
                      />
                      <button className="btn" onClick={() => importFileRef.current?.click()}>
                        <Upload size={12} /> JSON
                      </button>
                    </div>
                    <textarea
                      className="input tabular"
                      rows={6}
                      placeholder={t.accounts.pasteJsonOrArray}
                      value={importText}
                      onChange={(e) => setImportText(e.target.value)}
                      style={{ width: '100%', fontFamily: 'var(--font-mono)', fontSize: 11, resize: 'vertical' }}
                    />
                    <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
                      <button className="btn primary" disabled={!!busyMsg || !importText.trim()} onClick={() => void handleBatchOrSingleImport()}>
                        {t.accounts.importSubmit}
                      </button>
                    </div>
                  </div>
                )}
              </div>
            )}

            {/* OPTION 2: CREATE ISOLATED CAGE PROFILE */}
            {addChoice === 'cage' && (
              <div style={{ padding: 12, border: '1px solid var(--border)', borderRadius: 'var(--radius)', background: 'var(--surface-alt)', display: 'flex', flexDirection: 'column', gap: 10 }}>
                <input
                  className="input"
                  placeholder={t.accounts.profileName}
                  value={newName}
                  onChange={(e) => setNewName(e.target.value)}
                />
                <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8 }}>
                  <select className="select" value={newCountry} onChange={(e) => setNewCountry(e.target.value)}>
                    {Array.from(new Set([...Object.keys(REGION_PRESETS), newCountry].filter(Boolean))).map((cc) => (
                      <option key={cc} value={cc}>
                        {t.accounts.region}: {cc}
                      </option>
                    ))}
                  </select>
                  <select
                    className="select"
                    value={newNodeId}
                    onChange={(e) => {
                      const nid = e.target.value;
                      setNewNodeId(nid);
                      const node = nodes.find((n) => n.id === nid);
                      if (node) {
                        setNewCountry(node.country.toUpperCase());
                      }
                    }}
                  >
                    <option value="">{t.accounts.directNoNode}</option>
                    {nodes.map((n) => (
                      <option key={n.id} value={n.id}>
                        {n.label} ({n.country})
                      </option>
                    ))}
                  </select>
                </div>
                {(() => {
                  const selNode = nodes.find((n) => n.id === newNodeId);
                  const reg = REGION_PRESETS[newCountry] || REGION_PRESETS.US;
                  const matchNode = selNode && selNode.country.toUpperCase() === newCountry;
                  const tz = matchNode ? selNode.timezone_expected : reg.timezone;
                  const lang = matchNode ? selNode.lang_expected : reg.lang;
                  return (
                    <div className="tabular" style={{ fontSize: 11, color: 'var(--muted)' }}>
                      {tz} · {lang}
                    </div>
                  );
                })()}
                <label style={{ display: 'flex', alignItems: 'center', gap: 6, fontSize: 12 }}>
                  <input type="checkbox" checked={newStrict} onChange={(e) => setNewStrict(e.target.checked)} />
                  {t.accounts.strictFailClosed}
                </label>
                <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                  <button className="btn" disabled={!!busyMsg || !newName.trim()} onClick={() => void handleCreateCage(false)}>
                    <Plus size={13} /> {t.accounts.createProfile}
                  </button>
                  <button className="btn primary" disabled={!!busyMsg || !newName.trim()} onClick={() => void handleCreateCage(true)}>
                    <LogIn size={13} /> {t.accounts.createAndOAuth}
                  </button>
                </div>
              </div>
            )}
          </div>
        </div>,
        document.body,
      )}

      {/* Detail Inspector Modal (Opened via "Детали" on any tile or clicking Dashboard row) */}
      {detailProfile && createPortal(
        <div
          onClick={() => setDetailCageId(null)}
          style={{ position: 'fixed', inset: 0, background: 'rgba(0,0,0,0.68)', display: 'grid', placeItems: 'center', zIndex: 125, padding: 16 }}
        >
          <div
            className="cage-card"
            style={{ maxWidth: 880, width: '100%', maxHeight: '90vh', overflowY: 'auto', display: 'flex', flexDirection: 'column', gap: 14 }}
            onClick={(e) => e.stopPropagation()}
          >
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 8 }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                {detailProfile.is_caged !== false ? <CageHoodMiniIcon /> : <Globe size={18} color="var(--primary)" />}
                <strong style={{ fontSize: 15 }}>{detailProfile.display_name}</strong>
                <span style={{ fontSize: 11, padding: '2px 7px', border: '1px solid var(--border)', borderRadius: 'var(--radius)' }}>
                  {detailProfile.is_caged !== false ? t.accounts.badgeInCage : t.accounts.badgeDirect}
                </span>
              </div>
              <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
                {detailProfile.is_caged !== false ? (
                  <>
                    {detailProfile.runtime_status === 'RUNNING' ? (
                      <button className="btn" onClick={() => void runAction('Stopping...', async () => { await api.stopProfile(detailProfile.id); })}>
                        <Square size={12} /> {t.accounts.stop}
                      </button>
                    ) : (
                      <button className="btn primary" onClick={() => void runAction('Launching...', async () => { await api.launchProfile(detailProfile.id); })}>
                        <Play size={12} /> {t.accounts.launch}
                      </button>
                    )}
                    <button className="btn" onClick={() => void runAction('Diagnostics...', async () => { await api.runDiagnostics(detailProfile.id); })}>
                      <Activity size={12} /> {t.accounts.diagnostics}
                    </button>
                    <button className="btn" onClick={() => void runAction('Opening login...', async () => { await api.openSessionLogin(detailProfile.id, 'https://chatgpt.com/'); })}>
                      <LogIn size={12} /> {t.accounts.openLogin}
                    </button>
                    <button className="btn" onClick={() => void runAction('Switching to direct...', async () => { await api.updateProfile(detailProfile.id, { is_caged: false }); })}>
                      {t.accounts.removeFromCage}
                    </button>
                  </>
                ) : (
                  <button className="btn primary" onClick={() => void runAction('Moving to cage...', async () => { await api.updateProfile(detailProfile.id, { is_caged: true }); })}>
                    <Lock size={12} /> {t.accounts.upgradeToCage}
                  </button>
                )}
                <button
                  className="btn"
                  style={{ color: 'var(--danger)' }}
                  onClick={() =>
                    void runAction('Deleting profile...', async () => {
                      await api.deleteProfile(detailProfile.id, true);
                      setDetailCageId(null);
                    })
                  }
                >
                  <Trash2 size={12} />
                </button>
                <button className="btn" onClick={() => setDetailCageId(null)}>
                  <X size={13} />
                </button>
              </div>
            </div>
            {busyMsg && <div className="cage-card" style={{ borderColor: 'var(--primary)', fontSize: 12 }}>{busyMsg}</div>}
            {errMsg && <div className="cage-card" style={{ borderColor: 'var(--danger)', color: 'var(--danger)', fontSize: 12 }}>{errMsg}</div>}

            {/* Region / Node / Failover Editor */}
            {editEnv && (
              <div style={{ padding: 12, border: '1px solid var(--border)', borderRadius: 'var(--radius)', background: 'var(--surface-alt)', display: 'flex', flexDirection: 'column', gap: 10, fontSize: 12 }}>
                <div style={{ display: 'grid', gridTemplateColumns: 'repeat(4, 1fr)', gap: 8 }}>
                  <label style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                    <span style={{ color: 'var(--muted)', fontSize: 11 }}>{t.accounts.assignedNode}</span>
                    <select
                      className="select"
                      value={editNodeId}
                      onChange={(e) => {
                        const nid = e.target.value;
                        setEditNodeId(nid);
                        const node = nodes.find((n) => n.id === nid);
                        if (node && editEnv) {
                          setEditEnv({
                            ...editEnv,
                            country: node.country.toUpperCase(),
                            timezone: node.timezone_expected,
                            lang: node.lang_expected,
                            languages: deriveLanguages(node.lang_expected),
                          });
                        }
                      }}
                    >
                      <option value="">{t.accounts.directNoNode}</option>
                      {nodes.map((n) => (
                        <option key={n.id} value={n.id}>
                          {n.label} ({n.country})
                        </option>
                      ))}
                    </select>
                  </label>
                  <label style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                    <span style={{ color: 'var(--muted)', fontSize: 11 }}>{t.accounts.region}</span>
                    <input className="input" value={editEnv.country} onChange={(e) => setEditEnv({ ...editEnv, country: e.target.value.toUpperCase() })} />
                  </label>
                  <label style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                    <span style={{ color: 'var(--muted)', fontSize: 11 }}>Timezone</span>
                    <input className="input" value={editEnv.timezone} onChange={(e) => setEditEnv({ ...editEnv, timezone: e.target.value })} />
                  </label>
                  <label style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                    <span style={{ color: 'var(--muted)', fontSize: 11 }}>Lang</span>
                    <input
                      className="input"
                      value={editEnv.lang}
                      onChange={(e) => setEditEnv({ ...editEnv, lang: e.target.value, languages: deriveLanguages(e.target.value) })}
                    />
                  </label>
                </div>

                {nodes.length > 0 && (
                  <div>
                    <div style={{ color: 'var(--muted)', fontSize: 11, marginBottom: 4 }}>{t.accounts.backupNodes}</div>
                    <div style={{ display: 'flex', gap: 10, flexWrap: 'wrap' }}>
                      {nodes.filter((n) => n.id !== editNodeId).map((n) => (
                        <label key={n.id} style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}>
                          <input
                            type="checkbox"
                            checked={editBackups.includes(n.id)}
                            onChange={(e) =>
                              setEditBackups(
                                e.target.checked ? [...editBackups, n.id] : editBackups.filter((id) => id !== n.id),
                              )
                            }
                          />
                          {n.label} ({n.country})
                        </label>
                      ))}
                    </div>
                  </div>
                )}

                <div style={{ display: 'flex', gap: 14, flexWrap: 'wrap', alignItems: 'center' }}>
                  <label style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                    <input type="checkbox" checked={editEnv.strict_fail_closed} onChange={(e) => setEditEnv({ ...editEnv, strict_fail_closed: e.target.checked })} />
                    {t.accounts.strictFailClosed}
                  </label>
                  <label style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                    <input type="checkbox" checked={editEnv.auto_failover_same_region} onChange={(e) => setEditEnv({ ...editEnv, auto_failover_same_region: e.target.checked })} />
                    {t.accounts.autoFailover}
                  </label>
                  <label style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                    <input type="checkbox" checked={editEnv.open_diagnostics_on_launch} onChange={(e) => setEditEnv({ ...editEnv, open_diagnostics_on_launch: e.target.checked })} />
                    {t.accounts.openDiagOnLaunch}
                  </label>
                  {editNodeId && (
                    <button
                      type="button"
                      className="btn"
                      onClick={() => {
                        const node = nodes.find((n) => n.id === editNodeId);
                        if (!node) return;
                        setEditEnv({
                          ...editEnv,
                          country: node.country.toUpperCase(),
                          timezone: node.timezone_expected,
                          lang: node.lang_expected,
                          languages: deriveLanguages(node.lang_expected),
                        });
                      }}
                    >
                      <RefreshCw size={12} /> {t.accounts.syncFromNode}
                    </button>
                  )}
                  <button
                    className="btn primary"
                    onClick={() =>
                      void runAction(t.accounts.saveProfileConn, async () => {
                        await api.updateProfile(detailProfile.id, {
                          primary_node_id: editNodeId || null,
                          backup_node_ids: editBackups,
                          env_config: editEnv,
                          inherit_node_env: false,
                        });
                      })
                    }
                  >
                    <Save size={12} /> {t.accounts.saveProfileConn}
                  </button>
                </div>

                <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center', paddingTop: 6, borderTop: '1px solid var(--border)' }}>
                  <span className="tabular" style={{ fontSize: 11, color: 'var(--muted)' }}>
                    {t.accounts.deviceAndSession}: {detailProfile.device_id.slice(0, 12)}... ({detailProfile.session_status})
                  </span>
                  <button
                    className="btn"
                    onClick={() => void runAction('Marking session ACTIVE...', async () => { await api.updateSession(detailProfile.id, { session_status: 'ACTIVE' }); })}
                  >
                    <ShieldCheck size={12} /> {t.accounts.markSessionActive}
                  </button>
                  <button
                    className="btn"
                    onClick={async () => {
                      const envObj = await api.getCodexEnv(detailProfile.id);
                      setCodexEnvPreview(JSON.stringify(envObj, null, 2));
                    }}
                  >
                    <Terminal size={12} /> {t.accounts.showCodexEnv}
                  </button>
                  {detailProfile.is_caged !== false && (
                    <button
                      className="btn"
                      disabled={detailProfile.runtime_status === 'RUNNING'}
                      onClick={() => void runAction('Pruning cache...', async () => { await api.cleanupProfileCache(detailProfile.id); })}
                    >
                      {t.accounts.pruneCache}
                    </button>
                  )}
                </div>

                {codexEnvPreview && (
                  <pre className="tabular" style={{ margin: 0, padding: 8, background: 'var(--surface)', borderRadius: 'var(--radius)', border: '1px solid var(--border)', fontSize: 11, overflowX: 'auto' }}>
                    {codexEnvPreview}
                  </pre>
                )}
              </div>
            )}

            {/* Diagnostics Verdict */}
            {detailProfile.is_caged !== false && (
              <div style={{ padding: 12, border: '1px solid var(--border)', borderRadius: 'var(--radius)', background: 'var(--surface-alt)', fontSize: 12 }}>
                <div style={{ fontWeight: 700, marginBottom: 8 }}>{t.accounts.diagTitle}</div>
                {!detailDiag ? (
                  <div style={{ color: 'var(--muted)' }}>{t.accounts.diagEmpty}</div>
                ) : (
                  <div style={{ display: 'grid', gridTemplateColumns: 'repeat(4, 1fr)', gap: 10 }}>
                    <div>
                      <div style={{ color: 'var(--muted)', fontSize: 11 }}>{t.accounts.verdict}</div>
                      <strong style={{ color: detailDiag.verdict === 'PASS' ? 'var(--accent)' : 'var(--danger)' }}>
                        {detailDiag.verdict}
                      </strong>
                    </div>
                    <div>
                      <div style={{ color: 'var(--muted)', fontSize: 11 }}>{t.accounts.exitIp}</div>
                      <span className="tabular">{detailDiag.exit_ip || '—'}</span>
                    </div>
                    <div>
                      <div style={{ color: 'var(--muted)', fontSize: 11 }}>{t.accounts.webrtcDns}</div>
                      <span>{detailDiag.webrtc_leak || detailDiag.dns_leak ? t.accounts.mismatch : t.accounts.match}</span>
                    </div>
                    <div>
                      <div style={{ color: 'var(--muted)', fontSize: 11 }}>{t.accounts.tzLangRtt}</div>
                      <span className="tabular">{detailDiag.tz_actual} · {detailDiag.latency_ms ?? '—'} ms</span>
                    </div>
                  </div>
                )}
              </div>
            )}

            {/* Attach Codex OAuth / API Key & Existing Bindings inside this Profile */}
            <div style={{ padding: 12, border: '1px solid var(--border)', borderRadius: 'var(--radius)', background: 'var(--surface-alt)', display: 'flex', flexDirection: 'column', gap: 10, fontSize: 12 }}>
              <div style={{ fontWeight: 700 }}>{t.accounts.codexAuthTitle}</div>
              <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10 }}>
                <div style={{ padding: 10, border: '1px solid var(--border)', borderRadius: 'var(--radius)', background: 'var(--surface)', display: 'flex', flexDirection: 'column', gap: 8 }}>
                  <strong>{detailProfile.is_caged !== false ? t.accounts.oauthOption : t.accounts.directBrowserLogin}</strong>
                  <input className="input" placeholder={t.accounts.labelOptional} value={oauthLabel} onChange={(e) => setOauthLabel(e.target.value)} />
                  <button
                    className="btn primary"
                    disabled={!!busyMsg}
                    onClick={() =>
                      void runAction('OAuth...', async () => {
                        if (detailProfile.is_caged !== false) {
                          const flow = await api.startOAuth(detailProfile.id, oauthLabel || undefined, true);
                          await pollOAuthUntilDone(flow.flow_id, `Waiting OAuth login in ${detailProfile.slug}...`);
                        } else {
                          const flow = await api.startDirectOAuth({
                            account_label: oauthLabel || undefined,
                            node_id: detailProfile.primary_node_id,
                            pool_eligible: true,
                            open_system_browser: true,
                          });
                          await pollOAuthUntilDone(flow.flow_id, t.accounts.openingBrowser);
                        }
                        setOauthLabel('');
                      })
                    }
                  >
                    <LogIn size={13} /> {t.accounts.connectOAuth}
                  </button>
                </div>

                <div style={{ padding: 10, border: '1px solid var(--border)', borderRadius: 'var(--radius)', background: 'var(--surface)', display: 'flex', flexDirection: 'column', gap: 8 }}>
                  <strong>{t.accounts.apiKeyOption}</strong>
                  <div style={{ display: 'flex', gap: 6 }}>
                    <input className="input" placeholder={t.accounts.labelOptional} value={apiKeyLabel} onChange={(e) => setApiKeyLabel(e.target.value)} style={{ flex: 1 }} />
                    <input className="input" type="password" placeholder="sk-..." value={apiKeyInput} onChange={(e) => setApiKeyInput(e.target.value)} style={{ flex: 2 }} />
                    <button
                      className="btn"
                      disabled={!!busyMsg}
                      onClick={() =>
                        void runAction('API Key...', async () => {
                          if (!apiKeyInput.trim()) return;
                          await api.attachApiKey(detailProfile.id, {
                            account_label: apiKeyLabel || `${detailProfile.display_name} API`,
                            api_key: apiKeyInput.trim(),
                            pool_eligible: true,
                          });
                          setApiKeyInput('');
                        })
                      }
                    >
                      <KeyRound size={12} /> {t.accounts.attachApiKey}
                    </button>
                  </div>
                </div>
              </div>

              {detailBindings.map((b) => (
                <div
                  key={b.id}
                  style={{
                    padding: '8px 10px',
                    border: '1px solid var(--border)',
                    borderRadius: 'var(--radius)',
                    background: 'var(--surface)',
                    display: 'flex',
                    justifyContent: 'space-between',
                    alignItems: 'center',
                    flexWrap: 'wrap',
                    gap: 8,
                  }}
                >
                  <div>
                    <strong>{b.account_label}</strong>{' '}
                    <span style={{ opacity: 0.75 }}>({b.plan} · {b.scheduler_state})</span>
                  </div>
                  <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
                    <label style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}>
                      <input
                        type="checkbox"
                        checked={b.pool_eligible}
                        onChange={(e) => void runAction('Pool...', async () => { await api.updateBindingConfig(b.id, { pool_eligible: e.target.checked }); })}
                      />
                      {t.accounts.poolToggle}
                    </label>
                    <label style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}>
                      {t.accounts.concurrency}:
                      <input
                        type="number"
                        min={1}
                        max={16}
                        className="input"
                        style={{ width: 52, padding: '2px 6px' }}
                        value={b.concurrency_limit}
                        onChange={(e) => {
                          const v = Math.max(1, Number(e.target.value) || 1);
                          void runAction('Concurrency...', async () => { await api.updateBindingConfig(b.id, { concurrency_limit: v }); });
                        }}
                      />
                    </label>
                    <button className="btn" onClick={() => void runAction('CLI...', async () => { await api.activateBindingCli(b.id); })}>
                      <Terminal size={12} /> {t.accounts.activateCli}
                    </button>
                    {b.scheduler_state !== 'READY' && (
                      <button className="btn" onClick={() => void runAction('Reset...', async () => { await api.updateBindingConfig(b.id, { reset_cooldown: true }); })}>
                        {t.accounts.resetCooldown}
                      </button>
                    )}
                    {b.auth_type === 'oauth' && (
                      <button className="btn" onClick={() => void runAction('Refresh...', async () => { await api.refreshBinding(b.id); })}>
                        <RefreshCw size={12} />
                      </button>
                    )}
                    <button className="btn" onClick={() => void runAction('Delete', async () => { await api.deleteBinding(b.id); })}>
                      <Trash2 size={12} />
                    </button>
                  </div>
                </div>
              ))}
            </div>
          </div>
        </div>,
        document.body,
      )}
    </div>
  );
};
