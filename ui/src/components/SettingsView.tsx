import { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { AnimatePresence, motion } from 'framer-motion';
import { Check, ChevronDown, Eye, EyeOff, Loader2, Radar } from 'lucide-react';
import { ROUTER_MODES, isRouterSessionMode, tr } from '../i18n';
import type { Lang, RouterStatus, SettingsData, ThemeMode } from '../types';
import { GlassSwitch, KeycapCombo, SegmentedControl } from './Controls';

interface SettingsViewProps {
  lang: Lang;
  settings: SettingsData;
  defaultGateway: string;
  router: RouterStatus;
  saving: boolean;
  scanningUpnp: boolean;
  logoutBusy: boolean;
  error: string;
  onPreviewTheme: (theme: ThemeMode) => void;
  onScanUpnp: () => void;
  onLogoutRouter: () => void;
  onSave: (updates: Record<string, unknown>) => void;
}

function mapCodeToHotkey(code: string): string | null {
  if (code === 'Space') return 'SPACE';
  if (['PageUp', 'PageDown', 'End', 'Home', 'Insert', 'Delete'].includes(code)) return code;
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit[0-9]$/.test(code)) return code.slice(5);
  if (/^F([1-9]|1[0-2])$/.test(code)) return code;
  return null;
}

interface MenuCoords {
  left: number;
  width: number;
  top?: number;
  bottom?: number;
}

export function SettingsView(props: SettingsViewProps) {
  const { lang, settings, defaultGateway, router, saving, scanningUpnp, logoutBusy, error } = props;

  const [draftLang, setDraftLang] = useState<Lang>(settings.language);
  const [draftTheme, setDraftTheme] = useState<ThemeMode>(settings.theme);
  const [autostart, setAutostart] = useState(settings.autostart);
  const [hotkey, setHotkey] = useState(settings.hotkey);
  const [recording, setRecording] = useState(false);
  const [hotkeyHint, setHotkeyHint] = useState('');
  const [mode, setMode] = useState(settings.reconnect_mode);
  const [modeMenuOpen, setModeMenuOpen] = useState(false);
  const [menuCoords, setMenuCoords] = useState<MenuCoords | null>(null);
  const [host, setHost] = useState(settings.zte_host);
  const [user, setUser] = useState(settings.zte_user);
  const [pass, setPass] = useState('');
  const [showPass, setShowPass] = useState(false);
  const [clearPass, setClearPass] = useState(false);
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const [fbUrl, setFbUrl] = useState(settings.router_fallback_url);
  const [fbMethod, setFbMethod] = useState<'POST' | 'GET'>(settings.router_fallback_method);
  const [fbUser, setFbUser] = useState(settings.router_fallback_user);
  const [fbPass, setFbPass] = useState('');
  const [showFbPass, setShowFbPass] = useState(false);
  const [clearFbPass, setClearFbPass] = useState(false);

  const modeBtnRef = useRef<HTMLButtonElement>(null);
  const modeMenuRef = useRef<HTMLDivElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);

  // Clear one-shot password drafts once settings refresh from a save (even if hotkey_error kept Settings open).
  useEffect(() => {
    setPass('');
    setClearPass(false);
    setFbPass('');
    setClearFbPass(false);
  }, [settings]);

  // Hotkey recorder using physical e.code so Thai/non-Latin layouts work reliably.
  useEffect(() => {
    if (!recording) return;
    const onKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === 'Escape') {
        setRecording(false);
        setHotkeyHint('');
        return;
      }
      const key = mapCodeToHotkey(e.code);
      if (!key) return;
      const isFn = /^F([1-9]|1[0-2])$/.test(key);
      if (!isFn && !e.ctrlKey && !e.altKey && !e.shiftKey) {
        setHotkeyHint(tr(lang, 'hotkey_need_mod'));
        return;
      }
      const parts: string[] = [];
      if (e.ctrlKey) parts.push('Ctrl');
      if (e.altKey) parts.push('Alt');
      if (e.shiftKey) parts.push('Shift');
      parts.push(key);
      setHotkey(parts.join('+'));
      setHotkeyHint('');
      setRecording(false);
    };
    window.addEventListener('keydown', onKeyDown, true);
    return () => window.removeEventListener('keydown', onKeyDown, true);
  }, [lang, recording]);

  // Portal dropdown positioning + close on outside click, Escape, scroll, or resize.
  useEffect(() => {
    if (!modeMenuOpen) return;
    const updatePos = () => {
      const btn = modeBtnRef.current;
      if (!btn) return;
      const rect = btn.getBoundingClientRect();
      const spaceBelow = window.innerHeight - rect.bottom - 12;
      if (spaceBelow >= 256 || spaceBelow >= rect.top - 52) {
        setMenuCoords({ left: rect.left, width: rect.width, top: rect.bottom + 6 });
      } else {
        setMenuCoords({ left: rect.left, width: rect.width, bottom: window.innerHeight - rect.top + 6 });
      }
    };
    updatePos();

    const onDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (modeBtnRef.current?.contains(target) || modeMenuRef.current?.contains(target)) return;
      setModeMenuOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        setModeMenuOpen(false);
      }
    };
    const onScroll = () => setModeMenuOpen(false);
    const scroller = scrollRef.current;

    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('resize', updatePos);
    scroller?.addEventListener('scroll', onScroll, { passive: true });
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey, true);
      window.removeEventListener('resize', updatePos);
      scroller?.removeEventListener('scroll', onScroll);
    };
  }, [modeMenuOpen]);

  const handleSave = () => {
    const updates: Record<string, unknown> = {
      language: draftLang,
      theme: draftTheme,
      autostart,
      hotkey: hotkey.trim() || 'Ctrl+Alt+I',
      reconnect_mode: mode,
      router_fallback_url: fbUrl.trim(),
      router_fallback_method: fbMethod,
      router_fallback_user: fbUser.trim(),
    };
    const resolvedHost = host.trim() || '192.168.1.1';
    if (resolvedHost !== settings.zte_host) updates.zte_host = resolvedHost;
    if (user.trim() !== settings.zte_user) updates.zte_user = user.trim();
    if (pass) {
      updates.zte_pass = pass;
    } else if (clearPass) {
      updates.zte_pass = '';
      updates.clear_zte_pass = true;
    }
    if (fbPass) {
      updates.router_fallback_pass = fbPass;
    } else if (clearFbPass) {
      updates.router_fallback_pass = '';
      updates.clear_router_fallback_pass = true;
    }
    props.onSave(updates);
  };

  const currentModeObj = ROUTER_MODES.find((m) => m.id === mode) ?? ROUTER_MODES[0];
  const showClearPass = settings.zte_pass_set && !pass;
  const showLogout = isRouterSessionMode(settings.reconnect_mode) && router.logged_in;

  const portalMenu =
    modeMenuOpen && menuCoords
      ? createPortal(
          <AnimatePresence>
            <motion.div
              ref={modeMenuRef}
              initial={{ opacity: 0, y: menuCoords.top !== undefined ? -4 : 4, scale: 0.98 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, scale: 0.98 }}
              transition={{ duration: 0.13 }}
              style={{
                position: 'fixed',
                left: menuCoords.left,
                width: menuCoords.width,
                top: menuCoords.top,
                bottom: menuCoords.bottom,
              }}
              className="z-50 rounded-xl bg-white/96 dark:bg-[#161c26]/96 backdrop-blur-2xl border border-slate-900/12 dark:border-white/14 shadow-[0_14px_36px_rgba(0,0,0,0.22)] p-1 space-y-0.5"
            >
              {ROUTER_MODES.map((m) => {
                const active = m.id === mode;
                return (
                  <button
                    key={m.id}
                    type="button"
                    onClick={() => {
                      setMode(m.id);
                      setModeMenuOpen(false);
                    }}
                    className={`flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-[12px] transition-colors cursor-pointer ${
                      active
                        ? 'bg-emerald-600/12 text-emerald-700 dark:text-emerald-300 font-semibold'
                        : 'text-slate-700 hover:bg-slate-900/[0.05] dark:text-slate-200 dark:hover:bg-white/[0.08]'
                    }`}
                  >
                    <span className="truncate">{tr(lang, m.key)}</span>
                    {active && <Check className="h-3.5 w-3.5 shrink-0" />}
                  </button>
                );
              })}
            </motion.div>
          </AnimatePresence>,
          document.body,
        )
      : null;

  return (
    <div className="flex flex-1 flex-col min-h-0">
      <div ref={scrollRef} className="thin-scroll flex-1 overflow-y-auto px-4 py-2.5 space-y-2.5">
        {/* General */}
        <div>
          <div className="mb-1 px-1 text-[11px] font-semibold text-slate-500 dark:text-slate-400">
            {tr(lang, 'sec_general')}
          </div>
          <div className="glass-card rounded-2xl px-3.5 py-1 divide-y divide-slate-900/[0.06] dark:divide-white/[0.07]">
            <div className="flex items-center justify-between py-1.5">
              <span className="text-[12.5px] font-medium text-slate-800 dark:text-slate-100">{tr(lang, 'lang_label')}</span>
              <div className="w-[126px]">
                <SegmentedControl
                  id="settings-lang"
                  compact
                  options={[
                    { value: 'th', label: 'ไทย' },
                    { value: 'en', label: 'EN' },
                  ]}
                  value={draftLang}
                  onChange={setDraftLang}
                />
              </div>
            </div>

            <div className="flex items-center justify-between py-1.5">
              <span className="text-[12.5px] font-medium text-slate-800 dark:text-slate-100">
                {tr(lang, 'theme_label')}
              </span>
              <div className="w-[126px]">
                <SegmentedControl
                  id="settings-theme"
                  compact
                  options={[
                    { value: 'light', label: tr(lang, 'theme_light') },
                    { value: 'dark', label: tr(lang, 'theme_dark') },
                  ]}
                  value={draftTheme}
                  onChange={(next) => {
                    setDraftTheme(next);
                    props.onPreviewTheme(next);
                  }}
                />
              </div>
            </div>

            <div className="flex items-center justify-between py-1.5">
              <span className="text-[12.5px] font-medium text-slate-800 dark:text-slate-100">
                {tr(lang, 'autostart_label')}
              </span>
              <GlassSwitch checked={autostart} onChange={() => setAutostart((v) => !v)} />
            </div>
          </div>
        </div>

        {/* Connection & Shortcut */}
        <div>
          <div className="mb-1 px-1 text-[11px] font-semibold text-slate-500 dark:text-slate-400">
            {tr(lang, 'sec_connection')}
          </div>
          <div className="glass-card rounded-2xl px-3.5 py-2.5 space-y-2.5">
            <div>
              <label className="block mb-1 text-[11px] font-medium text-slate-500 dark:text-slate-400">
                {tr(lang, 'reconnect_mode_label')}
              </label>
              <button
                ref={modeBtnRef}
                type="button"
                aria-expanded={modeMenuOpen}
                onClick={() => setModeMenuOpen((o) => !o)}
                className="glass-input flex h-9 w-full items-center justify-between rounded-xl px-3 text-left text-[12.5px] font-medium text-slate-800 dark:text-slate-100 cursor-pointer"
              >
                <span className="truncate">{tr(lang, currentModeObj.key)}</span>
                <ChevronDown
                  className={`h-4 w-4 shrink-0 text-slate-400 transition-transform duration-200 ${
                    modeMenuOpen ? 'rotate-180' : ''
                  }`}
                />
              </button>
            </div>

            <div className="h-px bg-slate-900/[0.06] dark:bg-white/[0.07]" />

            <div>
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="text-[12.5px] font-medium text-slate-800 dark:text-slate-100">
                  {tr(lang, 'hotkey_label')}
                </span>
                <div className="flex flex-wrap items-center justify-end gap-2">
                  <KeycapCombo combo={hotkey || 'Ctrl+Alt+I'} />
                  <button
                    type="button"
                    onClick={() => {
                      setRecording((r) => !r);
                      setHotkeyHint('');
                    }}
                    className={`h-8 shrink-0 rounded-xl px-2.5 text-[11.5px] font-semibold transition-all cursor-pointer border ${
                      recording
                        ? 'bg-emerald-500/14 border-emerald-500/45 text-emerald-700 dark:text-emerald-300'
                        : 'bg-white/70 hover:bg-white dark:bg-white/[0.06] dark:hover:bg-white/[0.11] border-slate-900/10 dark:border-white/10 text-slate-700 dark:text-slate-200'
                    }`}
                  >
                    {recording ? tr(lang, 'recording_key') : tr(lang, 'record_key')}
                  </button>
                </div>
              </div>
              {hotkeyHint && <p className="mt-1 text-[11px] text-amber-700 dark:text-amber-300">{hotkeyHint}</p>}
            </div>
          </div>
        </div>

        {/* Router Account */}
        <div>
          <div className="mb-1 px-1 text-[11px] font-semibold text-slate-500 dark:text-slate-400">
            {tr(lang, 'zte_cred_label')}
          </div>
          <div className="glass-card rounded-2xl px-3.5 py-2.5 space-y-2">
            <div>
              <label className="block mb-1 text-[10.5px] font-medium text-slate-500 dark:text-slate-400">
                {tr(lang, 'host_label')}
              </label>
              <input
                type="text"
                value={host}
                onChange={(e) => setHost(e.target.value)}
                placeholder={defaultGateway || tr(lang, 'host_placeholder')}
                className="glass-input font-mono-num h-9 w-full rounded-xl px-3 text-[12.5px] text-slate-900 dark:text-slate-100 placeholder:text-slate-400"
              />
            </div>

            <div className="grid grid-cols-2 gap-2">
              <div>
                <label className="block mb-1 text-[10.5px] font-medium text-slate-500 dark:text-slate-400">
                  {tr(lang, 'user_label')}
                </label>
                <input
                  type="text"
                  value={user}
                  onChange={(e) => setUser(e.target.value)}
                  placeholder="admin"
                  className="glass-input h-9 w-full rounded-xl px-3 text-[12.5px] text-slate-900 dark:text-slate-100 placeholder:text-slate-400"
                />
              </div>
              <div>
                <label className="block mb-1 text-[10.5px] font-medium text-slate-500 dark:text-slate-400">
                  {tr(lang, 'pass_label')}
                </label>
                <div className="relative">
                  <input
                    type={showPass ? 'text' : 'password'}
                    value={pass}
                    onChange={(e) => {
                      setPass(e.target.value);
                      if (e.target.value) setClearPass(false);
                    }}
                    placeholder="••••••••"
                    className="glass-input h-9 w-full rounded-xl pl-3 pr-8 text-[12.5px] text-slate-900 dark:text-slate-100 placeholder:text-slate-400"
                  />
                  <button
                    type="button"
                    aria-label={showPass ? 'Hide password' : 'Show password'}
                    onClick={() => setShowPass((s) => !s)}
                    className="absolute right-2 top-1/2 -translate-y-1/2 text-slate-400 hover:text-slate-600 dark:hover:text-slate-200 cursor-pointer"
                  >
                    {showPass ? <EyeOff className="h-3.5 w-3.5" /> : <Eye className="h-3.5 w-3.5" />}
                  </button>
                </div>
              </div>
            </div>

            <p
              className={`text-[11px] leading-snug ${
                clearPass ? 'text-amber-700 dark:text-amber-300 font-medium' : 'text-slate-500 dark:text-slate-400'
              }`}
            >
              {clearPass
                ? tr(lang, 'will_clear_pass')
                : settings.zte_pass_set
                  ? tr(lang, 'zte_pass_saved')
                  : tr(lang, 'zte_hint')}
            </p>

            {(showClearPass || showLogout) && (
              <div className="flex items-center justify-between text-[11.5px] font-semibold">
                <div>
                  {showClearPass && (
                    <button
                      type="button"
                      onClick={() => setClearPass((c) => !c)}
                      className={`cursor-pointer transition-colors ${
                        clearPass
                          ? 'text-emerald-700 dark:text-emerald-400'
                          : 'text-rose-600 hover:text-rose-700 dark:text-rose-400'
                      }`}
                    >
                      {clearPass ? tr(lang, 'cancel') : tr(lang, 'clear_saved_pass')}
                    </button>
                  )}
                </div>
                {showLogout && (
                  <button
                    type="button"
                    disabled={logoutBusy}
                    onClick={props.onLogoutRouter}
                    className="text-slate-500 hover:text-rose-600 dark:text-slate-400 dark:hover:text-rose-400 transition-colors cursor-pointer disabled:opacity-50"
                  >
                    {tr(lang, 'logout_router')}
                  </button>
                )}
              </div>
            )}
          </div>
        </div>

        {/* Collapsible Custom HTTP */}
        <div className="glass-card rounded-2xl px-3.5 py-2">
          <button
            type="button"
            onClick={() => setAdvancedOpen((o) => !o)}
            className="flex h-6 w-full items-center justify-between text-[12px] font-semibold text-slate-600 hover:text-slate-900 dark:text-slate-300 dark:hover:text-white transition-colors cursor-pointer"
          >
            <span>{tr(lang, 'router_fallback_label')}</span>
            <ChevronDown
              className={`h-4 w-4 text-slate-400 transition-transform duration-200 ${advancedOpen ? 'rotate-180' : ''}`}
            />
          </button>

          <AnimatePresence initial={false}>
            {advancedOpen && (
              <motion.div
                initial={{ height: 0, opacity: 0 }}
                animate={{ height: 'auto', opacity: 1 }}
                exit={{ height: 0, opacity: 0 }}
                transition={{ duration: 0.18 }}
                className="overflow-hidden"
              >
                <div className="mt-2 pt-2.5 border-t border-slate-900/[0.06] dark:border-white/[0.07] space-y-2 pb-1">
                  <input
                    type="text"
                    value={fbUrl}
                    onChange={(e) => setFbUrl(e.target.value)}
                    placeholder="http://192.168.1.1/api/reconnect"
                    className="glass-input font-mono-num h-9 w-full rounded-xl px-3 text-[12px] text-slate-900 dark:text-slate-100 placeholder:text-slate-400"
                  />
                  <div className="grid grid-cols-2 items-center gap-2">
                    <SegmentedControl
                      id="fb-method"
                      compact
                      options={[
                        { value: 'POST', label: 'POST' },
                        { value: 'GET', label: 'GET' },
                      ]}
                      value={fbMethod}
                      onChange={setFbMethod}
                    />
                    <input
                      type="text"
                      value={fbUser}
                      onChange={(e) => setFbUser(e.target.value)}
                      placeholder={tr(lang, 'user_label')}
                      className="glass-input h-9 w-full rounded-xl px-3 text-[12px] text-slate-900 dark:text-slate-100 placeholder:text-slate-400"
                    />
                  </div>
                  <div className="relative">
                    <input
                      type={showFbPass ? 'text' : 'password'}
                      value={fbPass}
                      onChange={(e) => {
                        setFbPass(e.target.value);
                        if (e.target.value) setClearFbPass(false);
                      }}
                      placeholder={tr(lang, 'pass_label')}
                      className="glass-input h-9 w-full rounded-xl pl-3 pr-8 text-[12px] text-slate-900 dark:text-slate-100 placeholder:text-slate-400"
                    />
                    <button
                      type="button"
                      aria-label={showFbPass ? 'Hide password' : 'Show password'}
                      onClick={() => setShowFbPass((s) => !s)}
                      className="absolute right-2 top-1/2 -translate-y-1/2 text-slate-400 hover:text-slate-600 dark:hover:text-slate-200 cursor-pointer"
                    >
                      {showFbPass ? <EyeOff className="h-3.5 w-3.5" /> : <Eye className="h-3.5 w-3.5" />}
                    </button>
                  </div>
                  {settings.router_fallback_pass_set && !fbPass && (
                    <button
                      type="button"
                      onClick={() => setClearFbPass((c) => !c)}
                      className={`text-[11.5px] font-semibold cursor-pointer ${
                        clearFbPass ? 'text-emerald-700 dark:text-emerald-400' : 'text-rose-600 dark:text-rose-400'
                      }`}
                    >
                      {clearFbPass ? tr(lang, 'cancel') : tr(lang, 'clear_saved_pass')}
                    </button>
                  )}
                </div>
              </motion.div>
            )}
          </AnimatePresence>
        </div>

        {error && <p className="px-1 text-[12px] font-semibold text-rose-600 dark:text-rose-400">{error}</p>}
      </div>

      {/* Sticky Glass Footer */}
      <footer className="flex h-[52px] shrink-0 items-center justify-between px-4 border-t border-slate-900/[0.06] dark:border-white/[0.07] bg-white/50 dark:bg-slate-900/45 backdrop-blur-xl">
        <button
          type="button"
          disabled={scanningUpnp}
          onClick={props.onScanUpnp}
          className="inline-flex h-9 items-center gap-1.5 rounded-xl bg-slate-900/[0.05] hover:bg-slate-900/[0.09] dark:bg-white/[0.07] dark:hover:bg-white/[0.12] border border-slate-900/[0.06] dark:border-white/[0.08] px-3.5 text-[12.5px] font-semibold text-slate-700 dark:text-slate-200 transition-colors cursor-pointer disabled:opacity-55"
        >
          {scanningUpnp ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Radar className="h-3.5 w-3.5" />}
          <span>{tr(lang, 'scan_upnp')}</span>
        </button>

        <motion.button
          type="button"
          whileTap={{ scale: 0.97 }}
          disabled={saving}
          onClick={handleSave}
          className="glass-btn-primary inline-flex h-9 items-center gap-1.5 rounded-xl px-5 text-[13px] font-semibold text-white cursor-pointer disabled:opacity-60"
        >
          {saving && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
          <span>{saving ? tr(lang, 'saving') : tr(lang, 'save')}</span>
        </motion.button>
      </footer>

      {portalMenu}
    </div>
  );
}
