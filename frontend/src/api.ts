import type {
  AnalyticsRange,
  AnalyticsResponse,
  BatchImportAccountEntry,
  CageProfile,
  CodexBinding,
  ConnectionSettings,
  DashboardOverview,
  GatewayClient,
  LiveTelemetrySnapshot,
  LocalCliAuthStatus,
  NetworkDiagnostic,
  NetworkNode,
  ProfileEnvConfig,
  StoredTheme,
  ThemeConfig,
  UiSettings,
  UpdateStatusSnapshot,
  UpdaterConfig,
} from './types';

async function req<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(path, {
    headers: { 'Content-Type': 'application/json', ...(init?.headers || {}) },
    ...init,
  });
  const raw = await res.text();
  if (!res.ok) {
    let msg = `HTTP ${res.status}`;
    if (raw) {
      try {
        const data = JSON.parse(raw);
        if (data?.error) {
          msg = typeof data.error === 'string' ? data.error : JSON.stringify(data.error);
        } else {
          msg = raw;
        }
      } catch {
        msg = raw;
      }
    }
    throw new Error(msg);
  }
  if (!raw.trim()) {
    return {} as T;
  }
  return JSON.parse(raw) as T;
}

export const api = {
  overview: () => req<DashboardOverview>('/api/dashboard/overview'),
  analytics: (range: AnalyticsRange, from?: string, to?: string) => {
    const qs = new URLSearchParams({ range });
    if (from) qs.set('from', from);
    if (to) qs.set('to', to);
    return req<AnalyticsResponse>(`/api/analytics?${qs.toString()}`);
  },
  liveTelemetry: (windowSecs = 10) =>
    req<LiveTelemetrySnapshot>(`/api/telemetry/live?window_secs=${windowSecs}`),

  // Themes & UI settings
  listThemes: () => req<StoredTheme[]>('/api/themes'),
  saveTheme: (id: string, name: string, config: ThemeConfig) =>
    req<StoredTheme>('/api/themes', {
      method: 'POST',
      body: JSON.stringify({ id, name, config }),
    }),
  importTheme: (bundle: unknown) =>
    req<StoredTheme>('/api/themes/import', {
      method: 'POST',
      body: JSON.stringify(bundle),
    }),
  deleteTheme: (id: string) => req<{ deleted: boolean }>(`/api/themes/${id}`, { method: 'DELETE' }),
  getUiSettings: () => req<UiSettings>('/api/ui/settings'),
  saveUiSettings: (settings: UiSettings) =>
    req<UiSettings>('/api/ui/settings', {
      method: 'PUT',
      body: JSON.stringify(settings),
    }),

  // Profiles & Sessions
  createProfile: (payload: {
    display_name: string;
    slug?: string;
    primary_node_id: string | null;
    backup_node_ids?: string[];
    env_config: ProfileEnvConfig;
    inherit_node_env?: boolean;
    is_caged?: boolean;
  }) => req<CageProfile>('/api/profiles', { method: 'POST', body: JSON.stringify(payload) }),
  updateProfile: (
    id: string,
    payload: {
      display_name?: string;
      primary_node_id?: string | null;
      backup_node_ids?: string[];
      env_config?: ProfileEnvConfig;
      inherit_node_env?: boolean;
      is_caged?: boolean;
    },
  ) => req<CageProfile>(`/api/profiles/${id}`, { method: 'PATCH', body: JSON.stringify(payload) }),
  deleteProfile: (id: string, purgeDisk = false) =>
    req<{ deleted: boolean }>(`/api/profiles/${id}?purge_disk=${purgeDisk}`, { method: 'DELETE' }),
  launchProfile: (id: string) =>
    req<{ profile: CageProfile; diagnostic?: NetworkDiagnostic }>(`/api/profiles/${id}/launch`, {
      method: 'POST',
    }),
  stopProfile: (id: string) => req<CageProfile>(`/api/profiles/${id}/stop`, { method: 'POST' }),
  cleanupProfileCache: (id: string) =>
    req<{ freed_bytes: number }>(`/api/profiles/${id}/cleanup-cache`, { method: 'POST' }),
  runDiagnostics: (id: string) =>
    req<NetworkDiagnostic>(`/api/profiles/${id}/diagnostics`, { method: 'POST' }),
  openSessionLogin: (id: string, url?: string) =>
    req<CageProfile>(`/api/profiles/${id}/session/login`, {
      method: 'POST',
      body: JSON.stringify({ url }),
    }),
  updateSession: (
    id: string,
    payload: { session_status: string; session_note?: string | null; session_timer_until?: string | null },
  ) =>
    req<CageProfile>(`/api/profiles/${id}/session`, {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),
  getCodexEnv: (id: string) => req<Record<string, unknown>>(`/api/profiles/${id}/codex-env`),

  // Codex Authorization & Bindings
  startOAuth: (cageId: string, accountLabel?: string, poolEligible?: boolean) =>
    req<{ flow_id: string; auth_url: string; state: string }>(
      `/api/profiles/${cageId}/codex/oauth/start`,
      {
        method: 'POST',
        body: JSON.stringify({ account_label: accountLabel, pool_eligible: poolEligible }),
      },
    ),
  pollOAuth: (flowId: string) =>
    req<{ flow_id: string; state: string; binding_id?: string; error?: string }>(
      `/api/codex/oauth/${flowId}`,
    ),
  attachApiKey: (
    cageId: string,
    payload: {
      account_label: string;
      api_key: string;
      organization?: string;
      concurrency_limit?: number;
      pool_eligible?: boolean;
    },
  ) =>
    req<CodexBinding>(`/api/profiles/${cageId}/codex/api-key`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  refreshBinding: (id: string) =>
    req<CodexBinding>(`/api/bindings/${id}/refresh`, { method: 'POST' }),
  setBindingState: (id: string, scheduler_state: string, reason?: string) =>
    req<CodexBinding>(`/api/bindings/${id}/state`, {
      method: 'PUT',
      body: JSON.stringify({ scheduler_state, reason }),
    }),
  deleteBinding: (id: string) =>
    req<{ deleted: boolean }>(`/api/bindings/${id}`, { method: 'DELETE' }),

  // Nodes
  createNode: (payload: {
    label: string;
    scheme: 'http' | 'socks5h';
    host: string;
    port: number;
    username?: string;
    password?: string;
    country: string;
    city: string;
    timezone_expected: string;
    lang_expected: string;
    tier?: string;
    is_dedicated?: boolean;
  }) => req<NetworkNode>('/api/nodes', { method: 'POST', body: JSON.stringify(payload) }),
  importNodesJson: (raw: unknown) =>
    req<{ imported: number; skipped: number }>('/api/nodes/import-json', {
      method: 'POST',
      body: JSON.stringify(raw),
    }),
  probeNode: (id: string) => req<NetworkNode>(`/api/nodes/${id}/probe`, { method: 'POST' }),
  probeAllNodes: () => req<NetworkNode[]>('/api/nodes/probe-all', { method: 'POST' }),
  deleteNode: (id: string) => req<{ deleted: boolean }>(`/api/nodes/${id}`, { method: 'DELETE' }),

  // Connection Settings & Cockpit Codex Accounts
  getConnectionSettings: () => req<ConnectionSettings>('/api/connection/settings'),
  saveConnectionSettings: (settings: ConnectionSettings) =>
    req<ConnectionSettings>('/api/connection/settings', {
      method: 'PUT',
      body: JSON.stringify(settings),
    }),
  importNodesText: (text: string, default_country = 'US') =>
    req<{ imported: number; skipped: number }>('/api/nodes/import-text', {
      method: 'POST',
      body: JSON.stringify({ text, default_country }),
    }),
  getLocalCliStatus: () => req<LocalCliAuthStatus>('/api/codex/local-cli'),
  startDirectOAuth: (payload?: {
    account_label?: string;
    node_id?: string | null;
    pool_eligible?: boolean;
    open_system_browser?: boolean;
  }) =>
    req<{ flow_id: string; cage_id: string; auth_url: string; state: string }>(
      '/api/codex/oauth/direct/start',
      {
        method: 'POST',
        body: JSON.stringify(payload || {}),
      },
    ),
  importLocalCli: (payload?: { cage_id?: string; node_id?: string }) =>
    req<CodexBinding>('/api/codex/import-local-cli', {
      method: 'POST',
      body: JSON.stringify(payload || {}),
    }),
  importAuthJson: (payload: {
    cage_id?: string;
    account_label?: string;
    plan?: string;
    auth_json: unknown;
    pool_eligible?: boolean;
    create_profile_if_missing?: boolean;
    country?: string;
    node_id?: string;
    is_caged?: boolean;
  }) =>
    req<CodexBinding>('/api/codex/import-auth-json', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  batchImportAccounts: (payload: {
    accounts: BatchImportAccountEntry[];
    default_node_id?: string;
    default_country?: string;
    pool_eligible?: boolean;
  }) =>
    req<{ imported_count: number; imported: CodexBinding[]; errors: string[] }>(
      '/api/codex/batch-import',
      { method: 'POST', body: JSON.stringify(payload) },
    ),
  updateBindingConfig: (
    id: string,
    payload: {
      account_label?: string;
      plan?: string;
      concurrency_limit?: number;
      pool_eligible?: boolean;
      scheduler_state?: CodexBinding['scheduler_state'];
      reset_cooldown?: boolean;
    },
  ) =>
    req<CodexBinding>(`/api/bindings/${id}`, {
      method: 'PATCH',
      body: JSON.stringify(payload),
    }),
  activateBindingCli: (id: string) =>
    req<LocalCliAuthStatus>(`/api/bindings/${id}/activate-cli`, { method: 'POST' }),
  checkBindingQuota: (id: string, refresh = false) =>
    req<{ binding_id: string; http_status: number; quota: unknown }>(
      `/api/bindings/${id}/check-quota`,
      { method: 'POST', body: JSON.stringify({ refresh }) },
    ),
  wakeupBinding: (id: string) =>
    req<{ binding_id: string; http_status: number; quota: unknown }>(
      `/api/bindings/${id}/wakeup`,
      { method: 'POST' },
    ),
  checkAllQuotas: () =>
    req<{ checked: number; failed: number }>('/api/bindings/check-all-quotas', {
      method: 'POST',
    }),

  // Gateway Clients
  listGatewayClients: () => req<GatewayClient[]>('/api/gateway/clients'),
  createGatewayClient: (name: string, allowed_binding_ids: string[]) =>
    req<{ client: GatewayClient; api_key: string }>('/api/gateway/clients', {
      method: 'POST',
      body: JSON.stringify({ name, allowed_binding_ids }),
    }),
  getGatewayMasterKey: () => req<{ api_key: string }>('/api/gateway/master-key'),

  // System Updates (GitHub Releases)
  getUpdateStatus: () => req<UpdateStatusSnapshot>('/api/system/updates'),
  saveUpdateConfig: (payload: {
    github_repo?: string;
    auto_check?: boolean;
    include_prereleases?: boolean;
  }) =>
    req<UpdaterConfig>('/api/system/updates/config', {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),
  checkUpdates: () => req<UpdateStatusSnapshot>('/api/system/updates/check', { method: 'POST' }),
  installUpdate: () => req<UpdateStatusSnapshot>('/api/system/updates/install', { method: 'POST' }),
};
