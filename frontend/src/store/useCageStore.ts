import { create } from 'zustand';
import { api } from '../api';
import { applyThemeToDocument, playUiSound } from '../theme/themeEngine';
import type {
  AnalyticsMode,
  AnalyticsRange,
  AnalyticsResponse,
  ConnectionSettings,
  DashboardOverview,
  LayoutPreset,
  LiveTelemetrySnapshot,
  LocalCliAuthStatus,
  MascotMode,
  NavTab,
  StoredTheme,
  ThemeConfig,
  UiLanguage,
  UiSettings,
} from '../types';

const DEFAULT_LAYOUT: LayoutPreset = {
  density: 'compact',
  mascotSlot: 'right',
  blocks: [
    { id: 'analytics', visible: true, span: 8 },
    { id: 'stats', visible: true, span: 4 },
    { id: 'accounts', visible: true, span: 9 },
    { id: 'mascot', visible: true, span: 3 },
  ],
};

interface CageStore {
  activeTab: NavTab;
  selectedAccountId: string | null;
  overview: DashboardOverview | null;
  analytics: AnalyticsResponse | null;
  telemetry: LiveTelemetrySnapshot | null;
  analyticsMode: AnalyticsMode;
  analyticsRange: AnalyticsRange;
  customFrom: string;
  customTo: string;

  themes: StoredTheme[];
  uiSettings: UiSettings;
  connectionSettings: ConnectionSettings | null;
  localCliStatus: LocalCliAuthStatus | null;
  draftTheme: ThemeConfig | null;

  editMode: boolean;
  telemetryOpen: boolean;
  mascotOverride: MascotMode | null;
  windowHidden: boolean;
  loading: boolean;
  error: string | null;

  setTab: (tab: NavTab, accountId?: string | null) => void;
  setLanguage: (language: UiLanguage) => Promise<void>;
  setAnalyticsMode: (mode: AnalyticsMode) => void;
  setAnalyticsRange: (range: AnalyticsRange, from?: string, to?: string) => Promise<void>;
  setTelemetryOpen: (open: boolean) => void;
  setEditMode: (edit: boolean) => void;
  setWindowHidden: (hidden: boolean) => void;
  setMascotOverride: (m: MascotMode | null) => void;

  bootstrap: () => Promise<void>;
  refreshData: () => Promise<void>;
  refreshTelemetry: () => Promise<void>;
  saveConnectionSettings: (next: ConnectionSettings) => Promise<void>;

  switchTheme: (themeId: string) => Promise<void>;
  toggleThemeMode: () => Promise<void>;
  setDraftTheme: (cfg: ThemeConfig | null) => void;
  updateUiSettings: (patch: Partial<UiSettings>) => Promise<void>;
  togglePrivacyMode: () => Promise<void>;
  updateLayoutPreset: (presetName: string, layout: LayoutPreset) => Promise<void>;
  getActiveLayout: () => LayoutPreset;
  getActiveThemeConfig: () => ThemeConfig | null;
}

export const useCageStore = create<CageStore>((set, get) => ({
  activeTab: 'dashboard',
  selectedAccountId: null,
  overview: null,
  analytics: null,
  telemetry: null,
  analyticsMode: 'spend',
  analyticsRange: '24h',
  customFrom: '',
  customTo: '',

  themes: [],
  uiSettings: {
    language: 'ru',
    active_theme_id: 'neon',
    privacy_mode: false,
    mascot_enabled: true,
    mascot_frequency: 65,
    low_performance: false,
    reduced_motion: false,
    ui_sounds: false,
    active_layout_preset: 'default',
    layouts_json: { default: DEFAULT_LAYOUT },
    updated_at: '',
  },
  connectionSettings: null,
  localCliStatus: null,
  draftTheme: null,

  editMode: false,
  telemetryOpen: false,
  mascotOverride: null,
  windowHidden: false,
  loading: true,
  error: null,

  setTab: (tab, accountId = null) => {
    playUiSound('click', get().uiSettings.ui_sounds);
    set({ activeTab: tab, selectedAccountId: accountId });
  },

  setLanguage: async (language) => {
    playUiSound('click', get().uiSettings.ui_sounds);
    if (typeof document !== 'undefined') {
      document.documentElement.lang = language;
    }
    await get().updateUiSettings({ language });
  },

  setAnalyticsMode: (mode) => {
    playUiSound('click', get().uiSettings.ui_sounds);
    set({ analyticsMode: mode });
  },

  setAnalyticsRange: async (range, from, to) => {
    playUiSound('click', get().uiSettings.ui_sounds);
    set({ analyticsRange: range, customFrom: from || '', customTo: to || '' });
    try {
      const analytics = await api.analytics(range, from, to);
      set({ analytics });
    } catch (e) {
      set({ error: (e as Error).message });
    }
  },

  setTelemetryOpen: (open) => set({ telemetryOpen: open }),
  setEditMode: (edit) => set({ editMode: edit }),
  setWindowHidden: (hidden) => set({ windowHidden: hidden }),
  setMascotOverride: (m) => set({ mascotOverride: m }),

  bootstrap: async () => {
    set({ loading: true, error: null });
    try {
      const [
        ovRes,
        anRes,
        telRes,
        thRes,
        uiRes,
        connRes,
        cliRes,
      ] = await Promise.allSettled([
        api.overview(),
        api.analytics(get().analyticsRange),
        api.liveTelemetry(10),
        api.listThemes(),
        api.getUiSettings(),
        api.getConnectionSettings(),
        api.getLocalCliStatus(),
      ]);

      const errs: string[] = [];
      const overview = ovRes.status === 'fulfilled' ? ovRes.value : (errs.push(ovRes.reason?.message || 'overview'), null);
      const analytics = anRes.status === 'fulfilled' ? anRes.value : null;
      const telemetry = telRes.status === 'fulfilled' ? telRes.value : null;
      const themes = thRes.status === 'fulfilled' ? thRes.value : (errs.push(thRes.reason?.message || 'themes'), []);
      const uiSettingsRaw = uiRes.status === 'fulfilled' ? uiRes.value : get().uiSettings;
      const connectionSettings = connRes.status === 'fulfilled' ? connRes.value : null;
      const localCliStatus = cliRes.status === 'fulfilled' ? cliRes.value : null;

      const osReduced =
        typeof window !== 'undefined' &&
        window.matchMedia('(prefers-reduced-motion: reduce)').matches;
      const mergedSettings: UiSettings = {
        ...get().uiSettings,
        ...uiSettingsRaw,
        language: uiSettingsRaw.language === 'en' ? 'en' : 'ru',
        reduced_motion: Boolean(uiSettingsRaw.reduced_motion) || osReduced,
        layouts_json:
          uiSettingsRaw.layouts_json && Object.keys(uiSettingsRaw.layouts_json).length
            ? uiSettingsRaw.layouts_json
            : { default: DEFAULT_LAYOUT },
      };
      if (typeof document !== 'undefined') {
        document.documentElement.lang = mergedSettings.language;
      }
      set({
        overview,
        analytics,
        telemetry,
        themes,
        uiSettings: mergedSettings,
        connectionSettings,
        localCliStatus,
        loading: false,
        error: errs.length > 0 ? errs.join(' | ') : null,
      });
      const active =
        themes.find((t) => t.id === mergedSettings.active_theme_id)?.config ||
        themes[0]?.config;
      if (active) {
        applyThemeToDocument(active, {
          lowPerformance: mergedSettings.low_performance,
          reducedMotion: mergedSettings.reduced_motion,
        });
      }
    } catch (e) {
      set({ error: (e as Error).message, loading: false });
    }
  },

  refreshData: async () => {
    try {
      const { analyticsRange, customFrom, customTo } = get();
      const [ovRes, anRes, telRes, thRes, connRes, cliRes] = await Promise.allSettled([
        api.overview(),
        api.analytics(analyticsRange, customFrom || undefined, customTo || undefined),
        api.liveTelemetry(10),
        api.listThemes(),
        api.getConnectionSettings(),
        api.getLocalCliStatus(),
      ]);
      set((state) => ({
        overview: ovRes.status === 'fulfilled' ? ovRes.value : state.overview,
        analytics: anRes.status === 'fulfilled' ? anRes.value : state.analytics,
        telemetry: telRes.status === 'fulfilled' ? telRes.value : state.telemetry,
        themes: thRes.status === 'fulfilled' ? thRes.value : state.themes,
        connectionSettings: connRes.status === 'fulfilled' ? connRes.value : state.connectionSettings,
        localCliStatus: cliRes.status === 'fulfilled' ? cliRes.value : state.localCliStatus,
        error: ovRes.status === 'rejected' ? ovRes.reason?.message || 'refresh error' : null,
      }));
    } catch (e) {
      set({ error: (e as Error).message });
    }
  },

  saveConnectionSettings: async (next) => {
    const saved = await api.saveConnectionSettings(next);
    set({ connectionSettings: saved });
  },

  refreshTelemetry: async () => {
    try {
      const telemetry = await api.liveTelemetry(10);
      set({ telemetry });
    } catch {
      // silent telemetry tick
    }
  },

  switchTheme: async (themeId) => {
    const { themes, uiSettings } = get();
    const target = themes.find((t) => t.id === themeId);
    if (!target) return;
    playUiSound('switch', uiSettings.ui_sounds);
    const next = { ...uiSettings, active_theme_id: themeId };
    set({ uiSettings: next, draftTheme: null });
    applyThemeToDocument(target.config, {
      lowPerformance: next.low_performance,
      reducedMotion: next.reduced_motion,
    });
    try {
      await api.saveUiSettings(next);
    } catch (e) {
      set({ error: (e as Error).message });
    }
  },

  toggleThemeMode: async () => {
    const { themes, uiSettings } = get();
    const cur = themes.find((t) => t.id === uiSettings.active_theme_id) || themes[0];
    if (!cur) return;
    const curMode = cur.config.mode;
    const wantMode: 'dark' | 'light' = curMode === 'dark' ? 'light' : 'dark';
    const curFamily =
      cur.config.family ||
      (cur.id.startsWith('xp')
        ? 'xp'
        : cur.id.startsWith('pure')
          ? 'pure'
          : cur.id.startsWith('blacksite')
            ? 'blacksite'
            : cur.id.startsWith('neon')
              ? 'neon'
              : '');

    const pair =
      themes.find((t) => {
        const fam =
          t.config.family ||
          (t.id.startsWith('xp')
            ? 'xp'
            : t.id.startsWith('pure')
              ? 'pure'
              : t.id.startsWith('blacksite')
                ? 'blacksite'
                : t.id.startsWith('neon')
                  ? 'neon'
                  : '');
        return curFamily && fam === curFamily && t.config.mode === wantMode;
      }) || themes.find((t) => t.config.mode === wantMode);

    if (pair) {
      await get().switchTheme(pair.id);
    }
  },

  setDraftTheme: (cfg) => {
    set({ draftTheme: cfg });
    const { uiSettings } = get();
    const effective = cfg || get().getActiveThemeConfig();
    if (effective) {
      applyThemeToDocument(effective, {
        lowPerformance: uiSettings.low_performance,
        reducedMotion: uiSettings.reduced_motion,
      });
    }
  },

  updateUiSettings: async (patch) => {
    const next = { ...get().uiSettings, ...patch };
    set({ uiSettings: next });
    const active = get().draftTheme || get().getActiveThemeConfig();
    if (active) {
      applyThemeToDocument(active, {
        lowPerformance: next.low_performance,
        reducedMotion: next.reduced_motion,
      });
    }
    try {
      const saved = await api.saveUiSettings(next);
      set({ uiSettings: saved });
    } catch (e) {
      set({ error: (e as Error).message });
    }
  },

  togglePrivacyMode: async () => {
    const cur = get().uiSettings.privacy_mode;
    playUiSound('click', get().uiSettings.ui_sounds);
    await get().updateUiSettings({ privacy_mode: !cur });
  },

  updateLayoutPreset: async (presetName, layout) => {
    const { uiSettings } = get();
    const nextLayouts = { ...(uiSettings.layouts_json || {}), [presetName]: layout };
    await get().updateUiSettings({
      active_layout_preset: presetName,
      layouts_json: nextLayouts,
    });
  },

  getActiveLayout: () => {
    const { uiSettings } = get();
    return (
      uiSettings.layouts_json?.[uiSettings.active_layout_preset] ||
      uiSettings.layouts_json?.default ||
      DEFAULT_LAYOUT
    );
  },

  getActiveThemeConfig: () => {
    const { themes, uiSettings, draftTheme } = get();
    if (draftTheme) return draftTheme;
    return (
      themes.find((t) => t.id === uiSettings.active_theme_id)?.config ||
      themes[0]?.config ||
      null
    );
  },
}));
