import { useCallback, useEffect, useRef, useState } from 'react';
import { AnimatePresence, motion } from 'framer-motion';
import { api, subscribeEvents } from './api';
import { HistoryView } from './components/HistoryView';
import { HomeView } from './components/HomeView';
import { CaptchaModal, ConfirmModal } from './components/Modals';
import { SettingsView } from './components/SettingsView';
import { TitleBar } from './components/TitleBar';
import { copiedMsg, tr, upnpFoundMsg, upnpNotFoundMsg } from './i18n';
import {
  parseIp,
  parseSettings,
  parseWarp,
  type ActiveView,
  type HistoryRow,
  type IpState,
  type Outcome,
  type RouterStatus,
  type SettingsData,
  type ThemeMode,
  type WarpState,
} from './types';

const DEFAULT_SETTINGS = parseSettings({}, '192.168.1.1');

export default function App() {
  const [view, setView] = useState<ActiveView>('home');
  const [settings, setSettings] = useState<SettingsData>(DEFAULT_SETTINGS);
  const [theme, setTheme] = useState<ThemeMode>('light');
  const [defaultGateway, setDefaultGateway] = useState('192.168.1.1');
  const [version, setVersion] = useState('2.0.0');

  const [ip, setIp] = useState<IpState>({
    loaded: false,
    ok: false,
    ip: '',
    colo: '',
    colo_name: '',
    latency_ms: 0,
  });
  const [warp, setWarp] = useState<WarpState>({
    checking: true,
    installed: false,
    connected: false,
    mode: 'warp',
    error: '',
  });
  const [warpBusy, setWarpBusy] = useState(false);
  const [warpInstalling, setWarpInstalling] = useState(false);
  const [warpInstallPhase, setWarpInstallPhase] = useState('');
  const [router, setRouter] = useState<RouterStatus>({ host: '192.168.1.1', logged_in: false });
  const [routerAutoLoginBusy, setRouterAutoLoginBusy] = useState(false);
  const [routerLogoutBusy, setRouterLogoutBusy] = useState(false);
  const [history, setHistory] = useState<HistoryRow[]>([]);

  const [changing, setChanging] = useState(false);
  const [changePhase, setChangePhase] = useState('starting');
  const [elapsedSec, setElapsedSec] = useState(0);
  const [outcome, setOutcome] = useState<Outcome>(null);
  const [statusNote, setStatusNote] = useState<{ text: string; isError: boolean } | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [ipRefreshing, setIpRefreshing] = useState(false);

  const [settingsSaving, setSettingsSaving] = useState(false);
  const [settingsError, setSettingsError] = useState('');
  const [scanningUpnp, setScanningUpnp] = useState(false);
  const [confirmClearOpen, setConfirmClearOpen] = useState(false);

  const [captchaOpen, setCaptchaOpen] = useState(false);
  const [captchaLoading, setCaptchaLoading] = useState(false);
  const [captchaSubmitting, setCaptchaSubmitting] = useState(false);
  const [captchaImg, setCaptchaImg] = useState('');
  const [captchaCode, setCaptchaCode] = useState('');
  const [captchaError, setCaptchaError] = useState('');
  const pendingMethodRef = useRef<string | null>(null);

  const toastTimer = useRef<number | null>(null);
  const copyTimer = useRef<number | null>(null);
  const settingsRef = useRef(settings);
  settingsRef.current = settings;

  const lang = settings.language;

  const showToast = useCallback((msg: string) => {
    setToast(msg);
    if (toastTimer.current) window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), 3200);
  }, []);

  const applyTheme = useCallback((next: ThemeMode) => {
    setTheme(next);
    document.documentElement.classList.toggle('dark', next === 'dark');
    void api.setWindowTheme(next);
  }, []);

  const fetchCaptcha = useCallback(async (clearErr: boolean) => {
    setCaptchaLoading(true);
    if (clearErr) setCaptchaError('');
    try {
      const res = await api.getCaptcha();
      if (res.ok && res.image_data_url) {
        setCaptchaImg(res.image_data_url);
      } else {
        setCaptchaImg('');
        setCaptchaError(res.error || tr(settingsRef.current.language, 'err_fetch_captcha'));
      }
    } catch (e) {
      setCaptchaImg('');
      setCaptchaError(String(e));
    } finally {
      setCaptchaLoading(false);
    }
  }, []);

  const openCaptcha = useCallback(
    (pendingMethod: string | null, message: string) => {
      pendingMethodRef.current = pendingMethod;
      const cur = settingsRef.current;
      const hasCreds = cur.zte_user.trim().length > 0 && cur.zte_pass_set;
      setCaptchaCode('');
      setCaptchaImg('');
      setCaptchaSubmitting(false);
      setCaptchaError(hasCreds ? message : tr(cur.language, 'zte_cred_missing_err'));
      setCaptchaOpen(true);
      void fetchCaptcha(hasCreds && !message);
    },
    [fetchCaptcha],
  );

  const startChangeIp = useCallback(
    async (method: string) => {
      setChanging(true);
      setChangePhase('starting');
      setOutcome(null);
      setElapsedSec(0);
      const res = await api.changeIp(method);
      if (!res.started) {
        setChanging(false);
        setOutcome('error');
        setStatusNote({ text: res.error || tr(settingsRef.current.language, 'err_start_change'), isError: true });
      }
    },
    [],
  );

  // Elapsed timer while changing
  useEffect(() => {
    if (!changing) return;
    const started = performance.now();
    const id = window.setInterval(() => setElapsedSec((performance.now() - started) / 1000), 80);
    return () => window.clearInterval(id);
  }, [changing]);

  // Initial snapshot + probes + backend event stream + flash-free window reveal
  useEffect(() => {
    let cleanup: (() => void) | undefined;
    let alive = true;

    const boot = async () => {
      try {
        const snap = await api.getSnapshot();
        if (!alive) return;
        const parsed = parseSettings(snap.settings, snap.default_gateway);
        setSettings(parsed);
        setDefaultGateway(snap.default_gateway);
        setVersion(snap.version);
        setRouter(snap.router);
        setHistory(snap.history);
        setChanging(snap.changing);
        if (snap.hotkey_error) setStatusNote({ text: snap.hotkey_error, isError: true });
        applyTheme(parsed.theme);

        cleanup = await subscribeEvents({
          onIpUpdate: (raw) => setIp(parseIp(raw)),
          onWarpUpdate: (raw) => {
            const next = parseWarp(raw);
            if (next.error) setStatusNote({ text: next.error, isError: true });
            setWarp(next);
          },
          onWarpInstallPhase: (phase) => setWarpInstallPhase(phase),
          onRouterUpdate: (status) => setRouter(status),
          onHistoryAdded: (row) => setHistory((prev) => [row, ...prev].slice(0, 100)),
          onProgress: (ev) => {
            setChanging(ev.changing);
            setChangePhase(ev.phase);
            if (ev.phase === 'done') {
              setOutcome(ev.changed === false ? 'same' : 'changed');
              setStatusNote({ text: ev.message, isError: false });
            } else if (ev.phase === 'zte_auth_required') {
              setOutcome(null);
              setStatusNote({ text: ev.message, isError: false });
              openCaptcha(ev.pending_method || settingsRef.current.reconnect_mode, ev.message);
            } else if (ev.phase === 'error' || ev.phase === 'upnp_missing') {
              setOutcome('error');
              setStatusNote({ text: ev.message, isError: true });
            } else if (ev.message) {
              setStatusNote({ text: ev.message, isError: false });
            }
          },
        });
      } finally {
        if (alive) void api.showWindow();
      }

      void api.checkIp().then((raw) => alive && setIp(parseIp(raw)));
      void api.warpStatus().then((raw) => alive && setWarp(parseWarp(raw)));
    };

    void boot();
    return () => {
      alive = false;
      cleanup?.();
    };
  }, [applyTheme, openCaptcha]);

  // Escape key closes modals / sub-views
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      if (confirmClearOpen) {
        setConfirmClearOpen(false);
      } else if (captchaOpen) {
        pendingMethodRef.current = null;
        setCaptchaOpen(false);
      } else if (view === 'history') {
        setView('home');
      } else if (view === 'settings') {
        applyTheme(settingsRef.current.theme);
        setView('home');
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [applyTheme, captchaOpen, confirmClearOpen, view]);

  const handleCopyIp = (value: string, animateMain = false) => {
    if (!value || value === 'Offline' || value.startsWith('---')) return;
    void navigator.clipboard.writeText(value);
    showToast(copiedMsg(lang, value));
    if (animateMain) {
      setCopied(true);
      if (copyTimer.current) window.clearTimeout(copyTimer.current);
      copyTimer.current = window.setTimeout(() => setCopied(false), 1500);
    }
  };

  const handleRefreshIp = async () => {
    if (ipRefreshing) return;
    setIpRefreshing(true);
    try {
      const raw = await api.checkIp();
      setIp(parseIp(raw));
      showToast(tr(lang, 'refreshed_msg'));
    } finally {
      setIpRefreshing(false);
    }
  };

  const handleToggleTheme = async () => {
    const next: ThemeMode = theme === 'light' ? 'dark' : 'light';
    applyTheme(next);
    setSettings((s) => ({ ...s, theme: next }));
    const res = await api.updateSettings({ theme: next });
    if (!res.ok && res.error) setStatusNote({ text: res.error, isError: true });
  };

  const handleRouterSessionClick = async () => {
    if (settings.reconnect_mode.startsWith('huawei') && !router.logged_in) {
      setRouterAutoLoginBusy(true);
      try {
        const res = await api.routerAutoLogin();
        if (res.zte) setRouter(res.zte);
        if (res.ok) {
          showToast(tr(lang, 'zte_login_ok'));
        } else {
          openCaptcha(null, res.error || '');
        }
      } finally {
        setRouterAutoLoginBusy(false);
      }
    } else {
      openCaptcha(null, '');
    }
  };

  const handleCaptchaSubmit = async () => {
    const cur = settingsRef.current;
    if (!cur.zte_user.trim() || !cur.zte_pass_set) {
      setCaptchaError(tr(lang, 'zte_cred_missing_err'));
      return;
    }
    const trimmed = captchaCode.trim();
    if (!trimmed) {
      setCaptchaError(tr(lang, 'captcha_empty_err'));
      return;
    }
    setCaptchaSubmitting(true);
    setCaptchaError('');
    try {
      const res = await api.routerLogin(trimmed);
      if (res.zte) setRouter(res.zte);
      if (res.ok) {
        setCaptchaOpen(false);
        showToast(tr(lang, 'zte_login_ok'));
        const pending = pendingMethodRef.current;
        pendingMethodRef.current = null;
        if (pending) void startChangeIp(pending);
      } else {
        setCaptchaError(res.error || tr(cur.language, 'err_login_failed'));
        setCaptchaCode('');
        void fetchCaptcha(false);
      }
    } finally {
      setCaptchaSubmitting(false);
    }
  };

  const handleSaveSettings = async (updates: Record<string, unknown>) => {
    setSettingsSaving(true);
    setSettingsError('');
    try {
      const res = await api.updateSettings(updates);
      const parsed = parseSettings(res.settings, defaultGateway);
      setSettings(parsed);
      applyTheme(parsed.theme);
      if (res.router) setRouter(res.router);
      const err = res.error || res.hotkey_error;
      if (err) {
        setSettingsError(err);
      } else if (res.ok) {
        setView('home');
        showToast(tr(parsed.language, 'saved'));
      }
    } finally {
      setSettingsSaving(false);
    }
  };

  const handleScanUpnp = async () => {
    setScanningUpnp(true);
    showToast(tr(lang, 'scanning_upnp'));
    try {
      const res = await api.scanUpnp();
      const first = res.devices?.[0]?.friendly_name;
      setView('home');
      if (first) {
        showToast(upnpFoundMsg(lang, first));
      } else {
        setStatusNote({ text: upnpNotFoundMsg(lang, res.default_gateway || defaultGateway), isError: true });
      }
    } finally {
      setScanningUpnp(false);
    }
  };

  const handleLogoutRouter = async () => {
    setRouterLogoutBusy(true);
    try {
      const res = await api.routerLogout();
      if (res.zte) setRouter(res.zte);
      if (res.ok) {
        showToast(tr(lang, 'logged_out_router'));
      } else if (res.error) {
        setSettingsError(res.error);
      }
    } finally {
      setRouterLogoutBusy(false);
    }
  };

  const handleConfirmClear = async () => {
    setConfirmClearOpen(false);
    const res = await api.clearHistory();
    if (res.ok) {
      setHistory([]);
      if (view === 'history') setView('home');
      showToast(tr(lang, 'cleared'));
    }
  };

  const handleInstallWarp = async () => {
    if (warpInstalling) return;
    setWarpInstalling(true);
    setWarpInstallPhase('downloading');
    try {
      const res = await api.warpInstall();
      if (res.warp) setWarp(parseWarp(res.warp));
      const curLang = settingsRef.current.language;
      if (res.ok) {
        showToast(tr(curLang, res.reboot_required ? 'warp_installed_reboot' : 'warp_installed_ok'));
      } else if (res.cancelled) {
        showToast(tr(curLang, 'warp_install_cancelled'));
      } else {
        setStatusNote({ text: res.error || tr(curLang, 'warp_install_failed'), isError: true });
      }
    } catch (e) {
      setStatusNote({ text: String(e), isError: true });
    } finally {
      setWarpInstalling(false);
      setWarpInstallPhase('');
    }
  };

  const ambientClass = changing
    ? 'from-amber-400/20 via-amber-500/5 to-transparent dark:from-amber-500/18'
    : outcome === 'error'
      ? 'from-rose-400/20 via-rose-500/5 to-transparent dark:from-rose-500/18'
      : 'from-emerald-400/18 via-teal-400/5 to-transparent dark:from-emerald-500/16';

  return (
    <div className="glass-shell relative flex h-screen w-screen flex-col overflow-hidden text-slate-900 dark:text-slate-100">
      {/* Subtle top-ambient glass glow */}
      <div
        aria-hidden="true"
        className={`pointer-events-none absolute inset-x-0 top-0 h-56 bg-gradient-to-b transition-colors duration-700 ${ambientClass}`}
      />

      <TitleBar
        view={view}
        lang={lang}
        theme={theme}
        mode={settings.reconnect_mode}
        onBack={() => {
          if (view === 'settings') applyTheme(settings.theme);
          setSettingsError('');
          setView('home');
        }}
        onOpenSettings={() => {
          setSettingsError('');
          setView('settings');
        }}
        onToggleTheme={() => void handleToggleTheme()}
      />

      <main className="relative z-10 flex flex-1 flex-col min-h-0 overflow-hidden">
        <AnimatePresence mode="wait" initial={false}>
          {view === 'home' && (
            <motion.div
              key="home"
              initial={{ opacity: 0, x: -10 }}
              animate={{ opacity: 1, x: 0 }}
              exit={{ opacity: 0, x: -10 }}
              transition={{ duration: 0.16 }}
              className="flex flex-1 flex-col min-h-0"
            >
              <HomeView
                lang={lang}
                settings={settings}
                defaultGateway={defaultGateway}
                version={version}
                ip={ip}
                warp={warp}
                warpBusy={warpBusy}
                warpInstalling={warpInstalling}
                warpInstallPhase={warpInstallPhase}
                router={router}
                routerAutoLoginBusy={routerAutoLoginBusy}
                history={history}
                changing={changing}
                changePhase={changePhase}
                elapsedSec={elapsedSec}
                outcome={outcome}
                statusNote={statusNote}
                copied={copied}
                ipRefreshing={ipRefreshing}
                onChangeIp={() => void startChangeIp(settings.reconnect_mode)}
                onCopyIp={handleCopyIp}
                onRefreshIp={() => void handleRefreshIp()}
                onRouterSessionClick={() => void handleRouterSessionClick()}
                onInstallWarp={() => void handleInstallWarp()}
                onDownloadWarp={() => void api.openUrl('https://one.one.one.one/')}
                onToggleWarp={() => {
                  if (warpBusy) return;
                  setWarpBusy(true);
                  void api
                    .warpToggle(!warp.connected)
                    .then((res) => {
                      setWarp(parseWarp(res.warp));
                      setIp(parseIp(res.ip));
                    })
                    .catch((e) => setStatusNote({ text: String(e), isError: true }))
                    .finally(() => setWarpBusy(false));
                }}
                onSetWarpMode={(m) => {
                  if (warpBusy) return;
                  setWarpBusy(true);
                  void api
                    .warpSetMode(m)
                    .then((raw) => setWarp(parseWarp(raw)))
                    .catch((e) => setStatusNote({ text: String(e), isError: true }))
                    .finally(() => setWarpBusy(false));
                }}
                onOpenHistory={() => setView('history')}
                onRequestClearHistory={() => setConfirmClearOpen(true)}
              />
            </motion.div>
          )}

          {view === 'settings' && (
            <motion.div
              key="settings"
              initial={{ opacity: 0, x: 14 }}
              animate={{ opacity: 1, x: 0 }}
              exit={{ opacity: 0, x: 14 }}
              transition={{ duration: 0.18 }}
              className="flex flex-1 flex-col min-h-0"
            >
              <SettingsView
                lang={lang}
                settings={settings}
                defaultGateway={defaultGateway}
                router={router}
                saving={settingsSaving}
                scanningUpnp={scanningUpnp}
                logoutBusy={routerLogoutBusy}
                error={settingsError}
                onPreviewTheme={applyTheme}
                onScanUpnp={() => void handleScanUpnp()}
                onLogoutRouter={() => void handleLogoutRouter()}
                onSave={(updates) => void handleSaveSettings(updates)}
              />
            </motion.div>
          )}

          {view === 'history' && (
            <motion.div
              key="history"
              initial={{ opacity: 0, x: 14 }}
              animate={{ opacity: 1, x: 0 }}
              exit={{ opacity: 0, x: 14 }}
              transition={{ duration: 0.18 }}
              className="flex flex-1 flex-col min-h-0"
            >
              <HistoryView
                lang={lang}
                history={history}
                onCopyIp={(val) => handleCopyIp(val, false)}
                onRequestClear={() => setConfirmClearOpen(true)}
                onClose={() => setView('home')}
              />
            </motion.div>
          )}
        </AnimatePresence>
      </main>

      {/* Floating Glass Toast */}
      <AnimatePresence>
        {toast && (
          <motion.div
            initial={{ opacity: 0, y: 12, scale: 0.96 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 8, scale: 0.97 }}
            transition={{ type: 'spring', stiffness: 460, damping: 32 }}
            className="pointer-events-none fixed bottom-9 left-1/2 z-50 max-w-[calc(100%-32px)] -translate-x-1/2 truncate rounded-full bg-slate-900/90 dark:bg-slate-100/92 px-3.5 py-1.5 text-[12px] font-medium text-white dark:text-slate-900 shadow-[0_8px_24px_rgba(0,0,0,0.22)] backdrop-blur-xl"
          >
            {toast}
          </motion.div>
        )}
      </AnimatePresence>

      <CaptchaModal
        open={captchaOpen}
        lang={lang}
        loading={captchaLoading}
        submitting={captchaSubmitting}
        imageUrl={captchaImg}
        code={captchaCode}
        error={captchaError}
        autoBlocked={router.auto_blocked === true}
        onCodeChange={setCaptchaCode}
        onRefresh={() => void fetchCaptcha(true)}
        onOpenSettings={() => {
          setCaptchaOpen(false);
          setSettingsError('');
          setView('settings');
        }}
        onSubmit={() => void handleCaptchaSubmit()}
        onClose={() => {
          pendingMethodRef.current = null;
          setCaptchaOpen(false);
        }}
      />

      <ConfirmModal
        open={confirmClearOpen}
        title={tr(lang, 'confirm_clear_title')}
        body={tr(lang, 'confirm_clear')}
        cancelLabel={tr(lang, 'cancel')}
        confirmLabel={tr(lang, 'clear_history')}
        onCancel={() => setConfirmClearOpen(false)}
        onConfirm={() => void handleConfirmClear()}
      />
    </div>
  );
}
