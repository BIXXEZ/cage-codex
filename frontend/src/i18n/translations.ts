import { useCageStore } from '../store/useCageStore';
import type { NavTab, UiLanguage } from '../types';

export interface Translations {
  nav: Record<NavTab, string>;
  xpMenu: { file: string; accounts: string; nodes: string; tools: string; help: string };
  top: {
    themeSwitcher: string;
    toggleThemeMode: string;
    privacyTitle: string;
    editMode: string;
    done: string;
    languageTitle: string;
  };
  analytics: {
    title: string;
    spend: string;
    requests: string;
    tokens: string;
    apply: string;
    actual: string;
    estimated: string;
    actualSeries: string;
    estimatedSeries: string;
    success: string;
    failed: string;
    inputTokens: string;
    outputTokens: string;
    cachedTokens: string;
    vsPrev: string;
    na: string;
    ranges: { '1h': string; '24h': string; '7d': string; '30d': string; all: string; custom: string };
  };
  stats: {
    title: string;
    onlineAccounts: string;
    quota5h: string;
    quotaWeekly: string;
    unknown: string;
  };
  accountsTable: {
    title: string;
    private: string;
    visible: string;
    colAccount: string;
    colPlan: string;
    colStatus: string;
    col5h: string;
    colWeekly: string;
    colReset: string;
    colErrors: string;
    maskedPrefix: string;
    empty: string;
    errorDetails: string;
    close: string;
    statusOnline: string;
    statusCooldown: string;
    statusAuthReq: string;
    statusOffline: string;
    statusError: string;
  };
  telemetry: {
    live: string;
    showLog: string;
    hideLog: string;
    time: string;
    model: string;
    input: string;
    output: string;
    cached: string;
    latency: string;
    status: string;
    empty: string;
  };
  mascot: {
    title: string;
    customAlt: string;
    quotes: Record<string, string>;
    modes: Record<string, string>;
  };
  edit: {
    title: string;
    densityCompact: string;
    densityExpanded: string;
    mascotRight: string;
    mascotLeft: string;
    mascotFloating: string;
    modeGrid: string;
    modeFree: string;
    dragHint: string;
    newPresetPlaceholder: string;
    savePreset: string;
    reset: string;
    presetPrefix: string;
  };
  accounts: {
    subtabDirectory: string;
    subtabCages: string;
    localCliTitle: string;
    cliMissing: string;
    cliActive: string;
    cliAuthModeOk: string;
    cliAuthModeWarn: string;
    importFromCli: string;
    importAuthJson: string;
    exportSummary: string;
    checkAllQuotas: string;
    searchPlaceholder: string;
    allPlans: string;
    allStates: string;
    activateCli: string;
    checkQuota: string;
    wakeupPing: string;
    refreshToken: string;
    resetCooldown: string;
    poolToggle: string;
    concurrency: string;
    newProfile: string;
    profileName: string;
    region: string;
    directNoNode: string;
    strictFailClosed: string;
    createProfile: string;
    profilesList: string;
    cageTitle: string;
    launch: string;
    stop: string;
    diagnostics: string;
    openLogin: string;
    regionTzLang: string;
    assignedNode: string;
    backupNodes: string;
    autoFailover: string;
    openDiagOnLaunch: string;
    saveProfileConn: string;
    syncFromNode: string;
    deviceAndSession: string;
    markSessionActive: string;
    showCodexEnv: string;
    pruneCache: string;
    diagTitle: string;
    diagEmpty: string;
    verdict: string;
    exitIp: string;
    match: string;
    mismatch: string;
    webrtcDns: string;
    tzLangRtt: string;
    codexAuthTitle: string;
    oauthOption: string;
    apiKeyOption: string;
    labelOptional: string;
    connectOAuth: string;
    attachApiKey: string;
    selectOrCreate: string;
    importModalTitle: string;
    importModalHint: string;
    pasteJsonOrArray: string;
    importSubmit: string;
    cancel: string;
    addAccountBtn: string;
    filterAll: string;
    filterCaged: string;
    filterDirect: string;
    badgeInCage: string;
    badgeDirect: string;
    nodeLabel: string;
    upgradeToCage: string;
    removeFromCage: string;
    detailsBtn: string;
    addModalTitle: string;
    adviceBanner: string;
    choiceDirectTitle: string;
    choiceDirectDesc: string;
    directBrowserLogin: string;
    openingBrowser: string;
    directAuthUrlHint: string;
    choiceCageTitle: string;
    choiceCageDesc: string;
    createAndOAuth: string;
    quota5hLabel: string;
    quotaWeekLabel: string;
    noQuotaData: string;
    noBindingYet: string;
  };
  nodes: {
    addNodeTitle: string;
    importJson: string;
    importTextBtn: string;
    probeAll: string;
    labelPh: string;
    hostPh: string;
    portPh: string;
    userPh: string;
    passPh: string;
    countryPh: string;
    cityPh: string;
    addBtn: string;
    pasteModalTitle: string;
    pasteHint: string;
    importLinesBtn: string;
    configuredNodes: string;
    colLabel: string;
    endpoint: string;
    region: string;
    status: string;
    latency: string;
    exitIp: string;
    actions: string;
    probe: string;
    connectionSettingsTitle: string;
    saveConnectionSettings: string;
    savedConnectionMsg: string;
    routingStrategy: string;
    gatewayMode: string;
    globalProxyEnabled: string;
    globalProxyUrl: string;
    noProxyHosts: string;
    strictFailClosedDefault: string;
    autoFailoverDefault: string;
    maxQueueDepth: string;
    queueTimeoutMs: string;
    connectTimeoutSecs: string;
    requestTimeoutSecs: string;
    sessionAffinity: string;
    sessionAffinityTtl: string;
    autoSwitchEnabled: string;
    autoSwitch5h: string;
    autoSwitchWeekly: string;
    restrictFree: string;
    disableCooling: string;
    autoRefreshMinutes: string;
    autoSyncCli: string;
    openaiApiBase: string;
    codexBackendBase: string;
    openaiAuthBase: string;
    oauthClientId: string;
    ipEchoUrl: string;
  };
  gateway: {
    endpointTitle: string;
    baseUrlLabel: string;
    masterKeyLabel: string;
    hide: string;
    reveal: string;
    copy: string;
    copied: string;
    schedulerTitle: string;
    clientsTitle: string;
    clientPlaceholder: string;
    issueKey: string;
    newKeyNotice: string;
    name: string;
    prefix: string;
    enabled: string;
    lastUsed: string;
    yes: string;
    no: string;
    never: string;
  };
  logs: {
    filterPh: string;
    requestsTitle: string;
    eventsTitle: string;
    time: string;
    endpoint: string;
    model: string;
    tokensCol: string;
    duration: string;
    status: string;
    level: string;
    module: string;
    message: string;
  };
  appearance: {
    themesTitle: string;
    create: string;
    duplicate: string;
    save: string;
    importBtn: string;
    exportBtn: string;
    reset: string;
    previewTitle: string;
    previewDesc: string;
    primaryBtn: string;
    secondaryBtn: string;
    controlsTitle: string;
    themeName: string;
    modeVariant: string;
    darkMode: string;
    lightMode: string;
    fontFamily: string;
    radius: string;
    opacity: string;
    glow: string;
    bgFx: string;
    chartStyle: string;
    windowChrome: string;
    density: string;
    mascotGeometry: string;
    decorationsToggle: string;
    uploadBg: string;
    clearBg: string;
    uploadMascot: string;
    useSvgMascot: string;
  };
  settings: {
    uiTitle: string;
    languageLabel: string;
    enableMascot: string;
    mascotFreq: string;
    privacyMode: string;
    lowPerf: string;
    reducedMotion: string;
    uiSounds: string;
    storageTitle: string;
    loadingStorage: string;
    dataDir: string;
    browserBin: string;
    profilesTotal: string;
    sqliteDb: string;
    totalFootprint: string;
    withinBudget: string;
    overBudget: string;
    connectionQuickLink: string;
    updatesTitle: string;
    currentVersion: string;
    githubRepo: string;
    saveRepo: string;
    autoCheckUpdates: string;
    includePrereleases: string;
    checkNow: string;
    checkingUpdates: string;
    installPatch: string;
    installingPatch: string;
    upToDate: string;
    patchAvailable: string;
    openReleasePage: string;
    lastChecked: string;
    shaVerified: string;
  };
}

const RU: Translations = {
  nav: {
    dashboard: 'Дашборд',
    accounts: 'Аккаунты',
    nodes: 'Подключение',
    gateway: 'API Шлюз',
    logs: 'Логи',
    appearance: 'Темы',
    settings: 'Настройки',
  },
  xpMenu: {
    file: 'Файл',
    accounts: 'Аккаунты',
    nodes: 'Подключение',
    tools: 'Инструменты',
    help: 'Справка',
  },
  top: {
    themeSwitcher: 'Быстрая смена темы',
    toggleThemeMode: 'Переключить светлый / тёмный вариант темы',
    privacyTitle: 'Режим приватности (скрыть email)',
    editMode: 'Макет',
    done: 'Готово',
    languageTitle: 'Язык интерфейса (RU / EN)',
  },
  analytics: {
    title: 'Аналитика',
    spend: 'Расходы',
    requests: 'Запросы',
    tokens: 'Токены',
    apply: 'Применить',
    actual: 'Факт',
    estimated: 'Оценка',
    actualSeries: 'Фактические расходы',
    estimatedSeries: 'Расчётная стоимость',
    success: 'Успешно',
    failed: 'Ошибки',
    inputTokens: 'Входные токены (без кэша)',
    outputTokens: 'Выходные токены',
    cachedTokens: 'Кэшированные входные',
    vsPrev: 'к пред.',
    na: 'нет данных',
    ranges: {
      '1h': '1ч',
      '24h': '24ч',
      '7d': '7д',
      '30d': '30д',
      all: 'Всё время',
      custom: 'Период',
    },
  },
  stats: {
    title: 'Сводка квот',
    onlineAccounts: 'Активные аккаунты',
    quota5h: 'Квота 5ч (остаток)',
    quotaWeekly: 'Недельная (остаток)',
    unknown: 'Неизвестно',
  },
  accountsTable: {
    title: 'Аккаунты',
    private: 'Скрыто',
    visible: 'Открыто',
    colAccount: 'Аккаунт',
    colPlan: 'План',
    colStatus: 'Статус',
    col5h: '5ч',
    colWeekly: 'Неделя',
    colReset: 'Сброс',
    colErrors: 'Ошибки',
    maskedPrefix: 'Аккаунт',
    empty: 'Нет привязанных аккаунтов Codex. Откройте «Аккаунты» для создания профиля или импорта из CLI/Cockpit.',
    errorDetails: 'Детали ошибки',
    close: 'Закрыть',
    statusOnline: 'Онлайн',
    statusCooldown: 'Остывает',
    statusAuthReq: 'Нужен вход',
    statusOffline: 'Оффлайн',
    statusError: 'Ошибка',
  },
  telemetry: {
    live: 'ОНЛАЙН',
    showLog: 'Журнал запросов',
    hideLog: 'Скрыть журнал',
    time: 'Время',
    model: 'Модель',
    input: 'Вход',
    output: 'Выход',
    cached: 'Кэш',
    latency: 'Задержка',
    status: 'Статус',
    empty: 'Запросов пока не зафиксировано.',
  },
  mascot: {
    title: 'CODEX',
    customAlt: 'Маскот Codex',
    quotes: {
      idle: 'Наконец-то выходной',
      sleep: 'I need a break',
      working: "I'm coding, boss",
      busy: "I'm coding, boss",
      escape: 'LET ME OUT!',
      error: 'Ой, что-то пошло не так!',
      happy: 'Задача выполнена!',
      jump: 'Привет, босс!',
      offline: 'Все узлы оффлайн...',
      dance: '♪ Работаем в ритме',
      pet: '♡ Приятно!',
    },
    modes: {
      idle: 'idle',
      working: 'работа',
      escape: 'побег',
      sleep: 'сон',
      happy: 'рад',
    },
  },
  edit: {
    title: 'Редактор дашборда',
    densityCompact: 'Плотность: Компактно',
    densityExpanded: 'Плотность: Просторно',
    mascotRight: 'Маскот: Справа',
    mascotLeft: 'Маскот: Слева',
    mascotFloating: 'Маскот: В углу',
    modeGrid: 'Сетка',
    modeFree: 'Свободно по столу',
    dragHint: 'Тяните блок за :: чтобы перемещать по столу',
    newPresetPlaceholder: 'Новый пресет...',
    savePreset: 'Сохранить',
    reset: 'Сброс',
    presetPrefix: 'Макет',
  },
  accounts: {
    subtabDirectory: 'Аккаунты Cockpit & CLI',
    subtabCages: 'Изолированные профили (Cages)',
    localCliTitle: 'Текущая сессия Codex CLI / Desktop (~/.codex/auth.json)',
    cliMissing: 'Файл auth.json не найден на этом ПК.',
    cliActive: 'Активный аккаунт CLI',
    cliAuthModeOk: 'auth_mode корректный',
    cliAuthModeWarn: 'отсутствует auth_mode!',
    importFromCli: 'Импорт из ~/.codex',
    importAuthJson: 'Импорт auth.json / Cockpit JSON',
    exportSummary: 'Экспорт списка',
    checkAllQuotas: 'Обновить все квоты',
    searchPlaceholder: 'Поиск по email или метке...',
    allPlans: 'Все планы',
    allStates: 'Все статусы',
    activateCli: 'В CLI (~/.codex)',
    checkQuota: 'Квота',
    wakeupPing: 'Wakeup / Ping',
    refreshToken: 'Обновить токен',
    resetCooldown: 'Сброс паузы',
    poolToggle: 'В общем пуле',
    concurrency: 'Потоки',
    newProfile: 'Новый Cage-профиль',
    profileName: 'Название профиля (напр. Codex US #1)',
    region: 'Регион',
    directNoNode: 'Напрямую (без ноды)',
    strictFailClosed: 'Strict fail-closed (блокировать прямой трафик при падении ноды)',
    createProfile: 'Создать Cage-профиль',
    profilesList: 'Браузерные профили',
    cageTitle: 'Профиль',
    launch: 'Запуск',
    stop: 'Стоп',
    diagnostics: 'Диагностика',
    openLogin: 'Открыть логин',
    regionTzLang: 'Регион / TZ / Язык',
    assignedNode: 'Основная нода',
    backupNodes: 'Резервные ноды (Failover)',
    autoFailover: 'Автопереключение в том же регионе',
    openDiagOnLaunch: 'Открывать диагностику при старте браузера',
    saveProfileConn: 'Сохранить сетевые настройки профиля',
    syncFromNode: 'Синхр. с нодой',
    deviceAndSession: 'Device ID и сессия',
    markSessionActive: 'Подтвердить веб-сессию',
    showCodexEnv: 'Показать CODEX_HOME env',
    pruneCache: 'Очистить кэш',
    diagTitle: 'Сетевая диагностика профиля',
    diagEmpty: 'Снимков диагностики ещё нет. Нажмите «Запуск» или «Диагностика».',
    verdict: 'Вердикт',
    exitIp: 'Exit IP',
    match: 'Совпадает',
    mismatch: 'Несовпадение',
    webrtcDns: 'WebRTC / DNS',
    tzLangRtt: 'TZ / Язык / RTT',
    codexAuthTitle: 'Авторизация Codex и токены',
    oauthOption: 'Вариант A — Codex OAuth (через браузер профиля)',
    apiKeyOption: 'Вариант B — Официальный API Key',
    labelOptional: 'Метка (необяз.)',
    connectOAuth: 'Подключить Codex OAuth',
    attachApiKey: 'Привязать ключ',
    selectOrCreate: 'Создайте или выберите профиль слева.',
    importModalTitle: 'Импорт Codex auth.json или пакета аккаунтов Cockpit',
    importModalHint: 'Вставьте содержимое auth.json, объект токенов или JSON-массив аккаунтов. Токены шифруются через Windows DPAPI Vault, а auth_mode="chatgpt" сохраняется автоматически.',
    pasteJsonOrArray: 'Вставьте JSON или выберите файл...',
    importSubmit: 'Импортировать в Vault',
    cancel: 'Отмена',
    addAccountBtn: 'Добавить',
    filterAll: 'Все',
    filterCaged: 'В клетке',
    filterDirect: 'Прямые',
    badgeInCage: 'В КЛЕТКЕ',
    badgeDirect: 'ПРЯМОЙ',
    nodeLabel: 'Нода / Страна',
    upgradeToCage: 'В клетку',
    removeFromCage: 'Без клетки (Прямой)',
    detailsBtn: 'Детали',
    addModalTitle: 'Добавить аккаунт или клетку',
    adviceBanner: 'Подсказка: прямая авторизация через ваш браузер быстрее для простых аккаунтов, но часть аккаунтов не пускает или требует совпадения устройства и IP. Если аккаунт не подключается напрямую — используйте клетку (желательно держать все ключевые аккаунты в клетке).',
    choiceDirectTitle: 'Прямой аккаунт (без клетки)',
    choiceDirectDesc: 'Вход через ваш основной браузер (OAuth), импорт ~/.codex или auth.json / API-ключа.',
    directBrowserLogin: 'Войти через ваш браузер',
    openingBrowser: 'Ожидаем вход в вашем браузере (localhost:1455)...',
    directAuthUrlHint: 'Если вкладка не открылась автоматически, откройте вручную:',
    choiceCageTitle: 'Профиль в клетке (KC Browser)',
    choiceCageDesc: 'Отдельный браузер с куками, устройством и привязанной страной прокси-ноды.',
    createAndOAuth: 'Создать и сразу OAuth',
    quota5hLabel: 'Лимит 5ч',
    quotaWeekLabel: 'Неделя',
    noQuotaData: 'Квота ещё не проверялась',
    noBindingYet: 'Браузерная клетка без токена Codex',
  },
  nodes: {
    addNodeTitle: 'Добавить прокси-ноду',
    importJson: 'Импорт nodes JSON',
    importTextBtn: 'Вставить списком URI',
    probeAll: 'Проверить все',
    labelPh: 'Метка (напр. node-de-1)',
    hostPh: 'Хост / IP',
    portPh: 'Порт',
    userPh: 'Логин (опц.)',
    passPh: 'Пароль (опц.)',
    countryPh: 'Страна (US, DE...)',
    cityPh: 'Город',
    addBtn: 'Добавить',
    pasteModalTitle: 'Пакетное добавление прокси',
    pasteHint: 'По одной строке: socks5h://user:pass@host:port, http://user:pass@host:port или host:port:user:pass',
    importLinesBtn: 'Импортировать прокси',
    configuredNodes: 'Настроенные ноды',
    colLabel: 'Метка',
    endpoint: 'Адрес',
    region: 'Регион',
    status: 'Статус',
    latency: 'Пинг',
    exitIp: 'Exit IP',
    actions: 'Действия',
    probe: 'Тест',
    connectionSettingsTitle: 'Глобальная настройка подключения, пула и Cockpit Auto-Switch',
    saveConnectionSettings: 'Сохранить настройки подключения',
    savedConnectionMsg: 'Настройки подключения сохранены.',
    routingStrategy: 'Стратегия маршрутизации',
    gatewayMode: 'Режим шлюза',
    globalProxyEnabled: 'Глобальный fallback-прокси (если не задана нода)',
    globalProxyUrl: 'URL глобального прокси',
    noProxyHosts: 'Прямые хосты (no_proxy)',
    strictFailClosedDefault: 'Strict fail-closed по умолчанию для новых профилей',
    autoFailoverDefault: 'Авто-failover на резервную ноду того же региона',
    maxQueueDepth: 'Макс. глубина очереди',
    queueTimeoutMs: 'Таймаут очереди (мс)',
    connectTimeoutSecs: 'Таймаут подключения (сек)',
    requestTimeoutSecs: 'Таймаут запроса (сек)',
    sessionAffinity: 'Привязка диалога к аккаунту (Session Affinity)',
    sessionAffinityTtl: 'TTL привязки (мин)',
    autoSwitchEnabled: 'Автопереключение Cockpit по порогу квоты',
    autoSwitch5h: 'Порог остатка 5ч (%)',
    autoSwitchWeekly: 'Порог остатка за неделю (%)',
    restrictFree: 'Не использовать Free-аккаунты в общем пуле',
    disableCooling: 'Отключить авто-cooldown при временных сбоях',
    autoRefreshMinutes: 'Интервал авто-обновления токенов (мин)',
    autoSyncCli: 'Синхронизировать auth.json с CODEX_HOME при обновлении',
    openaiApiBase: 'OpenAI API Base URL',
    codexBackendBase: 'Codex Backend Base URL',
    openaiAuthBase: 'OpenAI OAuth Issuer URL',
    oauthClientId: 'OAuth Client ID',
    ipEchoUrl: 'Сервис проверки Exit IP',
  },
  gateway: {
    endpointTitle: 'Единый CAGE API Gateway',
    baseUrlLabel: 'OpenAI-совместимый Base URL',
    masterKeyLabel: 'Локальный Master Key (DPAPI Vault)',
    hide: 'Скрыть',
    reveal: 'Показать',
    copy: 'Копировать',
    copied: 'Скопировано!',
    schedulerTitle: 'Состояния планировщика ресурсов',
    clientsTitle: 'Клиентские API ключи',
    clientPlaceholder: 'Название клиента (напр. Cursor / Codex CLI)',
    issueKey: 'Выпустить ключ',
    newKeyNotice: 'Новый ключ (сохраните сейчас)',
    name: 'Клиент',
    prefix: 'Префикс',
    enabled: 'Активен',
    lastUsed: 'Последнее использование',
    yes: 'Да',
    no: 'Нет',
    never: 'Никогда',
  },
  logs: {
    filterPh: 'Фильтр по событиям и запросам...',
    requestsTitle: 'История запросов API',
    eventsTitle: 'Системные события',
    time: 'Время',
    endpoint: 'Эндпоинт',
    model: 'Модель',
    tokensCol: 'Вход / Выход / Кэш',
    duration: 'Длит.',
    status: 'Статус',
    level: 'Уровень',
    module: 'Модуль',
    message: 'Сообщение',
  },
  appearance: {
    themesTitle: 'Встроенные и пользовательские темы',
    create: 'Создать',
    duplicate: 'Дублировать',
    save: 'Сохранить',
    importBtn: 'Импорт',
    exportBtn: 'Экспорт .cagetheme',
    reset: 'Сброс',
    previewTitle: 'Theme Studio — Предпросмотр',
    previewDesc: 'Шрифты, скругление, прозрачность, неон и виджеты обновляются мгновенно без перезагрузки.',
    primaryBtn: 'Основная кнопка',
    secondaryBtn: 'Обычная',
    controlsTitle: 'Настройки визуальной темы',
    themeName: 'Название темы',
    modeVariant: 'Светлая / Тёмная',
    darkMode: 'Тёмная',
    lightMode: 'Светлая',
    fontFamily: 'Шрифт',
    radius: 'Скругление углов',
    opacity: 'Прозрачность панелей',
    glow: 'Неоновое свечение',
    bgFx: 'Фоновые эффекты',
    chartStyle: 'Стиль графиков',
    windowChrome: 'Стиль окна',
    density: 'Плотность',
    mascotGeometry: 'Клетка / голова маскота',
    decorationsToggle: 'Декоративные текстуры и HUD-метки',
    uploadBg: 'Загрузить фон',
    clearBg: 'Убрать фон',
    uploadMascot: 'Свой GIF/WebP маскот',
    useSvgMascot: 'Вернуть SVG-маскота',
  },
  settings: {
    uiTitle: 'Интерфейс, маскот и производительность',
    languageLabel: 'Язык программы',
    enableMascot: 'Показывать маскота Codex',
    mascotFreq: 'Частота анимаций маскота',
    privacyMode: 'Режим приватности (скрывать email на дашборде)',
    lowPerf: 'Режим низкой нагрузки (без blur, glow и эффектов)',
    reducedMotion: 'Уменьшение анимаций (Reduced Motion)',
    uiSounds: 'Ретро звуковые эффекты UI',
    storageTitle: 'Диск и бюджет (≤ 2 ГБ для 10 профилей)',
    loadingStorage: 'Загрузка телеметрии диска...',
    dataDir: 'Каталог данных',
    browserBin: 'Движок Chromium',
    profilesTotal: 'Профили всего',
    sqliteDb: 'База SQLite',
    totalFootprint: 'Общий объём',
    withinBudget: 'В РАМКАХ БЮДЖЕТА',
    overBudget: 'ПРЕВЫШЕН БЮДЖЕТ',
    connectionQuickLink: 'Открыть настройки сети и прокси →',
    updatesTitle: 'Обновления и патчи с GitHub',
    currentVersion: 'Текущая версия',
    githubRepo: 'Репозиторий GitHub (owner/repo)',
    saveRepo: 'Сохранить',
    autoCheckUpdates: 'Проверять обновления при запуске',
    includePrereleases: 'Включать pre-release / beta сборки',
    checkNow: 'Проверить обновления',
    checkingUpdates: 'Проверка GitHub...',
    installPatch: 'Скачать и установить патч',
    installingPatch: 'Установка и перезапуск...',
    upToDate: 'Установлена актуальная версия',
    patchAvailable: 'Доступен патч',
    openReleasePage: 'Открыть релиз на GitHub ↗',
    lastChecked: 'Последняя проверка',
    shaVerified: 'SHA-256 проверен',
  },
};

const EN: Translations = {
  nav: {
    dashboard: 'Dashboard',
    accounts: 'Accounts',
    nodes: 'Connection',
    gateway: 'API Gateway',
    logs: 'Logs',
    appearance: 'Appearance',
    settings: 'Settings',
  },
  xpMenu: {
    file: 'File',
    accounts: 'Accounts',
    nodes: 'Connection',
    tools: 'Tools',
    help: 'Help',
  },
  top: {
    themeSwitcher: 'Quick Theme Switcher',
    toggleThemeMode: 'Toggle Dark / Light variant of current theme',
    privacyTitle: 'Privacy Mode (mask emails)',
    editMode: 'Edit',
    done: 'Done',
    languageTitle: 'Interface Language (RU / EN)',
  },
  analytics: {
    title: 'Analytics',
    spend: 'Spend',
    requests: 'Requests',
    tokens: 'Tokens',
    apply: 'Apply',
    actual: 'Actual',
    estimated: 'Estimated',
    actualSeries: 'Actual Spend',
    estimatedSeries: 'Estimated Cost',
    success: 'Success',
    failed: 'Failed',
    inputTokens: 'Input Tokens (uncached)',
    outputTokens: 'Output Tokens',
    cachedTokens: 'Cached Input Tokens',
    vsPrev: 'vs prev',
    na: 'N/A',
    ranges: {
      '1h': '1h',
      '24h': '24h',
      '7d': '7d',
      '30d': '30d',
      all: 'All time',
      custom: 'Custom range',
    },
  },
  stats: {
    title: 'Quota Summary',
    onlineAccounts: 'Online Accounts',
    quota5h: '5h Quota Remaining',
    quotaWeekly: 'Weekly Quota Remaining',
    unknown: 'Unknown',
  },
  accountsTable: {
    title: 'Accounts',
    private: 'Private',
    visible: 'Visible',
    colAccount: 'Account',
    colPlan: 'Plan',
    colStatus: 'Status',
    col5h: '5h',
    colWeekly: 'Weekly',
    colReset: 'Reset',
    colErrors: 'Errors',
    maskedPrefix: 'Account',
    empty: 'No Codex accounts linked yet. Open Accounts to create a cage profile or import from CLI/Cockpit.',
    errorDetails: 'Error Details',
    close: 'Close',
    statusOnline: 'Online',
    statusCooldown: 'Cooldown',
    statusAuthReq: 'Auth Req',
    statusOffline: 'Offline',
    statusError: 'Error',
  },
  telemetry: {
    live: 'LIVE',
    showLog: 'Live Request Log',
    hideLog: 'Hide Requests',
    time: 'Time',
    model: 'Model',
    input: 'Input',
    output: 'Output',
    cached: 'Cached',
    latency: 'Latency',
    status: 'Status',
    empty: 'No requests recorded yet.',
  },
  mascot: {
    title: 'CODEX',
    customAlt: 'Custom Codex Mascot',
    quotes: {
      idle: 'Наконец-то выходной',
      sleep: 'I need a break',
      working: "I'm coding, boss",
      busy: "I'm coding, boss",
      escape: 'LET ME OUT!',
      error: 'Something went wrong!',
      happy: 'Task completed!',
      jump: 'Hello boss!',
      offline: 'All nodes offline...',
      dance: '♪ In the flow',
      pet: '♡ Nice!',
    },
    modes: {
      idle: 'idle',
      working: 'working',
      escape: 'escape',
      sleep: 'sleep',
      happy: 'happy',
    },
  },
  edit: {
    title: 'Dashboard Edit Mode',
    densityCompact: 'Density: Compact',
    densityExpanded: 'Density: Expanded',
    mascotRight: 'Mascot: Right',
    mascotLeft: 'Mascot: Left',
    mascotFloating: 'Mascot: Floating Corner',
    modeGrid: 'Grid',
    modeFree: 'Free Desktop',
    dragHint: 'Drag any :: header to reposition',
    newPresetPlaceholder: 'New preset...',
    savePreset: 'Save Preset',
    reset: 'Reset',
    presetPrefix: 'Preset',
  },
  accounts: {
    subtabDirectory: 'Cockpit & CLI Accounts',
    subtabCages: 'Isolated Cages (Profiles)',
    localCliTitle: 'Host Codex CLI / Desktop Session (~/.codex/auth.json)',
    cliMissing: 'auth.json not found on this PC.',
    cliActive: 'Active CLI Account',
    cliAuthModeOk: 'auth_mode valid',
    cliAuthModeWarn: 'missing auth_mode!',
    importFromCli: 'Import ~/.codex',
    importAuthJson: 'Import auth.json / Cockpit JSON',
    exportSummary: 'Export List',
    checkAllQuotas: 'Refresh All Quotas',
    searchPlaceholder: 'Search email or label...',
    allPlans: 'All Plans',
    allStates: 'All States',
    activateCli: 'Switch CLI',
    checkQuota: 'Quota',
    wakeupPing: 'Wakeup',
    refreshToken: 'Refresh',
    resetCooldown: 'Reset Cooldown',
    poolToggle: 'Pool Eligible',
    concurrency: 'Concurrency',
    newProfile: 'New Cage Profile',
    profileName: 'Profile Name (e.g. Codex US #1)',
    region: 'Region',
    directNoNode: 'Direct (no node)',
    strictFailClosed: 'Strict fail-closed (no direct leak if node dead)',
    createProfile: 'Create Cage Profile',
    profilesList: 'Browser Profiles',
    cageTitle: 'Cage',
    launch: 'Launch',
    stop: 'Stop',
    diagnostics: 'Diagnostics',
    openLogin: 'Open Login',
    regionTzLang: 'Region / TZ / Lang',
    assignedNode: 'Primary Node',
    backupNodes: 'Backup Failover Nodes',
    autoFailover: 'Same-region auto failover',
    openDiagOnLaunch: 'Open diagnostics on launch',
    saveProfileConn: 'Save Profile Network Config',
    syncFromNode: 'Sync from node',
    deviceAndSession: 'Device ID & Session',
    markSessionActive: 'Mark Session Active',
    showCodexEnv: 'Show CODEX_HOME Env',
    pruneCache: 'Prune Cache',
    diagTitle: 'Network Diagnostics',
    diagEmpty: 'No diagnostic snapshot yet. Click Launch or Diagnostics to test Exit IP, WebRTC, DNS, and TZ.',
    verdict: 'Verdict',
    exitIp: 'Exit IP',
    match: 'Match',
    mismatch: 'Mismatch',
    webrtcDns: 'WebRTC / DNS',
    tzLangRtt: 'TZ / Lang / RTT',
    codexAuthTitle: 'Codex Authorization & Tokens',
    oauthOption: 'Option A — Codex OAuth (in Cage Browser)',
    apiKeyOption: 'Option B — Official API Key',
    labelOptional: 'Label (optional)',
    connectOAuth: 'Connect Codex OAuth',
    attachApiKey: 'Attach',
    selectOrCreate: 'Select or create a browser cage profile on the left.',
    importModalTitle: 'Import Codex auth.json or Cockpit Account Batch',
    importModalHint: 'Paste auth.json, token JSON, or an array of Cockpit accounts. Secrets are sealed in Windows DPAPI Vault with auth_mode="chatgpt" preserved automatically.',
    pasteJsonOrArray: 'Paste JSON or pick file...',
    importSubmit: 'Import into Vault',
    cancel: 'Cancel',
    addAccountBtn: 'Add',
    filterAll: 'All',
    filterCaged: 'In Cage',
    filterDirect: 'Direct',
    badgeInCage: 'IN CAGE',
    badgeDirect: 'DIRECT',
    nodeLabel: 'Node / Country',
    upgradeToCage: 'Move to Cage',
    removeFromCage: 'Make Direct (No Cage)',
    detailsBtn: 'Details',
    addModalTitle: 'Add Account or Cage',
    adviceBanner: 'Tip: direct login via your default browser is fast, but strict accounts often fail without matching device, cookies, and IP. If direct login fails, create a Cage profile (or upgrade any tile to a Cage in 1 click).',
    choiceDirectTitle: 'Direct Account (No Cage)',
    choiceDirectDesc: 'Authorize via your own browser (OAuth), import ~/.codex, auth.json, or an API key.',
    directBrowserLogin: 'Login via Your Browser',
    openingBrowser: 'Waiting for login in your browser (localhost:1455)...',
    directAuthUrlHint: 'If your browser tab did not open, click manually:',
    choiceCageTitle: 'Isolated Cage Profile (KC Browser)',
    choiceCageDesc: 'Isolated browser container with persistent cookies, device ID, and dedicated proxy region.',
    createAndOAuth: 'Create & Launch OAuth',
    quota5hLabel: '5h Quota',
    quotaWeekLabel: 'Weekly',
    noQuotaData: 'Quota not checked yet',
    noBindingYet: 'Browser cage ready (no Codex token yet)',
  },
  nodes: {
    addNodeTitle: 'Add Proxy Node',
    importJson: 'Import nodes JSON',
    importTextBtn: 'Paste Proxy URIs',
    probeAll: 'Probe All',
    labelPh: 'Label (e.g. node10)',
    hostPh: 'Host / IP',
    portPh: 'Port',
    userPh: 'Username (opt.)',
    passPh: 'Password (opt.)',
    countryPh: 'Country (US, DE...)',
    cityPh: 'City',
    addBtn: 'Add',
    pasteModalTitle: 'Batch Import Proxy URIs',
    pasteHint: 'One per line: socks5h://user:pass@host:port, http://user:pass@host:port, or host:port:user:pass',
    importLinesBtn: 'Import Proxies',
    configuredNodes: 'Configured Nodes',
    colLabel: 'Label',
    endpoint: 'Endpoint',
    region: 'Region',
    status: 'Status',
    latency: 'Latency',
    exitIp: 'Exit IP',
    actions: 'Actions',
    probe: 'Probe',
    connectionSettingsTitle: 'Connection, Pool Routing & Cockpit Auto-Switch Settings',
    saveConnectionSettings: 'Save Connection Settings',
    savedConnectionMsg: 'Connection settings saved.',
    routingStrategy: 'Routing Strategy',
    gatewayMode: 'Gateway Mode',
    globalProxyEnabled: 'Global fallback proxy (when cage has no node)',
    globalProxyUrl: 'Global Proxy URL',
    noProxyHosts: 'Direct bypass hosts (no_proxy)',
    strictFailClosedDefault: 'Strict fail-closed default for new profiles',
    autoFailoverDefault: 'Auto-failover to same-region healthy backup node',
    maxQueueDepth: 'Max Queue Depth',
    queueTimeoutMs: 'Queue Wait Timeout (ms)',
    connectTimeoutSecs: 'Connect Timeout (sec)',
    requestTimeoutSecs: 'Request Timeout (sec)',
    sessionAffinity: 'Conversation Session Affinity',
    sessionAffinityTtl: 'Affinity TTL (min)',
    autoSwitchEnabled: 'Cockpit Auto-Switch on Quota Threshold',
    autoSwitch5h: '5h Remaining Threshold (%)',
    autoSwitchWeekly: 'Weekly Remaining Threshold (%)',
    restrictFree: 'Exclude Free Tier from Pool Routing',
    disableCooling: 'Disable Automatic Transient Cooldown',
    autoRefreshMinutes: 'Background Token Refresh (min)',
    autoSyncCli: 'Keep CODEX_HOME auth.json synced on refresh',
    openaiApiBase: 'OpenAI API Base URL',
    codexBackendBase: 'Codex Backend Base URL',
    openaiAuthBase: 'OpenAI OAuth Issuer URL',
    oauthClientId: 'OAuth Client ID',
    ipEchoUrl: 'Exit IP Echo Probe URL',
  },
  gateway: {
    endpointTitle: 'CAGE API Gateway Endpoint',
    baseUrlLabel: 'Unified OpenAI-Compatible Base URL',
    masterKeyLabel: 'Default Local Master Key (DPAPI Vault)',
    hide: 'Hide',
    reveal: 'Reveal',
    copy: 'Copy',
    copied: 'Copied!',
    schedulerTitle: 'Resource Scheduler States',
    clientsTitle: 'Gateway Client Keys',
    clientPlaceholder: 'Client app name (e.g. Cursor / Codex CLI)',
    issueKey: 'Issue Key',
    newKeyNotice: 'New key (copy now)',
    name: 'Name',
    prefix: 'Prefix',
    enabled: 'Enabled',
    lastUsed: 'Last Used',
    yes: 'Yes',
    no: 'No',
    never: 'Never',
  },
  logs: {
    filterPh: 'Filter events & requests...',
    requestsTitle: 'Request History',
    eventsTitle: 'System Events',
    time: 'Time',
    endpoint: 'Endpoint',
    model: 'Model',
    tokensCol: 'In / Out / Cache',
    duration: 'Duration',
    status: 'Status',
    level: 'Level',
    module: 'Module',
    message: 'Message',
  },
  appearance: {
    themesTitle: 'Built-in & Custom Themes',
    create: 'Create',
    duplicate: 'Duplicate',
    save: 'Save',
    importBtn: 'Import',
    exportBtn: 'Export .cagetheme',
    reset: 'Reset',
    previewTitle: 'Theme Studio — Live Preview',
    previewDesc: 'Live typography, corner radius, glow, opacity, and controls update in real time.',
    primaryBtn: 'Primary Action',
    secondaryBtn: 'Secondary',
    controlsTitle: 'Theme Controls',
    themeName: 'Theme Name',
    modeVariant: 'Dark / Light Mode',
    darkMode: 'Dark',
    lightMode: 'Light',
    fontFamily: 'Font Family',
    radius: 'Border Radius',
    opacity: 'Opacity',
    glow: 'Neon Glow',
    bgFx: 'Background FX',
    chartStyle: 'Chart Style',
    windowChrome: 'Window Chrome',
    density: 'Density',
    mascotGeometry: 'Mascot Cage / Head',
    decorationsToggle: 'Enable decorative textures & HUD marks',
    uploadBg: 'Upload Background',
    clearBg: 'Clear BG',
    uploadMascot: 'Upload Mascot GIF/WebP',
    useSvgMascot: 'Use SVG Mascot',
  },
  settings: {
    uiTitle: 'Interface, Mascot & Performance',
    languageLabel: 'Application Language',
    enableMascot: 'Enable Codex Mascot',
    mascotFreq: 'Mascot Animation Frequency',
    privacyMode: 'Privacy Mode (mask emails on Dashboard)',
    lowPerf: 'Low Performance Mode (disable blur, glow & FX)',
    reducedMotion: 'Reduced Motion',
    uiSounds: 'Retro UI Sound Effects',
    storageTitle: 'Storage Footprint & Budget (≤ 2 GB for 10 Profiles)',
    loadingStorage: 'Loading storage telemetry...',
    dataDir: 'Data Directory',
    browserBin: 'Browser Engine',
    profilesTotal: 'Profiles Total',
    sqliteDb: 'SQLite Database',
    totalFootprint: 'Total Footprint',
    withinBudget: 'WITHIN BUDGET',
    overBudget: 'OVER BUDGET',
    connectionQuickLink: 'Open Connection & Proxy Settings →',
    updatesTitle: 'GitHub Releases & Auto-Updater',
    currentVersion: 'Current Version',
    githubRepo: 'GitHub Repository (owner/repo)',
    saveRepo: 'Save',
    autoCheckUpdates: 'Check for patches on startup',
    includePrereleases: 'Include pre-release builds',
    checkNow: 'Check for Updates',
    checkingUpdates: 'Checking GitHub...',
    installPatch: 'Download & Install Patch',
    installingPatch: 'Downloading / Installing...',
    upToDate: 'You are up to date',
    patchAvailable: 'Patch available',
    openReleasePage: 'View Release on GitHub ↗',
    lastChecked: 'Last checked',
    shaVerified: 'SHA-256 verified',
  },
};

export const DICT: Record<UiLanguage, Translations> = { ru: RU, en: EN };

export function useT(): Translations {
  const lang = useCageStore((s) => s.uiSettings.language || 'ru');
  return DICT[lang] || RU;
}
