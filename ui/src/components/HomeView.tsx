import { AnimatePresence, motion } from 'framer-motion';
import {
  Check,
  Clock,
  Cloud,
  Copy,
  Download,
  ExternalLink,
  KeyRound,
  Loader2,
  MapPin,
  RefreshCw,
  ShieldCheck,
} from 'lucide-react';
import { isRouterSessionMode, tr } from '../i18n';
import type { HistoryRow, IpState, Lang, Outcome, RouterStatus, SettingsData, WarpState } from '../types';
import { GlassSwitch, KeycapCombo, RollingIp, SegmentedControl, SignalBars } from './Controls';

const WARP_OPTIONS = [
  { value: 'warp', label: 'WARP' },
  { value: 'doh', label: 'DNS' },
  { value: 'warp+doh', label: 'WARP+DoH' },
  { value: 'proxy', label: 'Proxy' },
] as const;

interface HomeViewProps {
  lang: Lang;
  settings: SettingsData;
  defaultGateway: string;
  version: string;
  ip: IpState;
  warp: WarpState;
  warpBusy: boolean;
  warpInstalling: boolean;
  warpInstallPhase: string;
  router: RouterStatus;
  routerAutoLoginBusy: boolean;
  history: HistoryRow[];
  changing: boolean;
  changePhase: string;
  elapsedSec: number;
  outcome: Outcome;
  statusNote: { text: string; isError: boolean } | null;
  copied: boolean;
  ipRefreshing: boolean;
  onChangeIp: () => void;
  onCopyIp: (ip: string, animateMain?: boolean) => void;
  onRefreshIp: () => void;
  onRouterSessionClick: () => void;
  onInstallWarp: () => void;
  onDownloadWarp: () => void;
  onToggleWarp: () => void;
  onSetWarpMode: (mode: string) => void;
  onOpenHistory: () => void;
  onRequestClearHistory: () => void;
}

function formatRowTime(createdAt: string, todayPrefix: string): string {
  if (createdAt.startsWith(todayPrefix)) {
    return createdAt.slice(11, 16) || createdAt;
  }
  return createdAt.slice(5, 16) || createdAt;
}

export function HomeView(props: HomeViewProps) {
  const {
    lang,
    settings,
    defaultGateway,
    version,
    ip,
    warp,
    warpBusy,
    warpInstalling,
    warpInstallPhase,
    router,
    routerAutoLoginBusy,
    history,
    changing,
    changePhase,
    elapsedSec,
    outcome,
    statusNote,
    copied,
    ipRefreshing,
  } = props;

  const titleKey = changing
    ? 'state_busy'
    : outcome === 'changed'
      ? 'state_done'
      : outcome === 'same'
        ? 'state_same'
        : outcome === 'error'
          ? 'state_error'
          : 'state_ready';

  const phaseLabel =
    changePhase === 'terminating'
      ? tr(lang, 'hero_reconnecting')
      : changePhase === 'waiting_ip'
        ? tr(lang, 'hero_waiting_ip')
        : tr(lang, 'hero_connecting');

  const actionLabel = changing
    ? phaseLabel
    : outcome === 'changed' || outcome === 'same'
      ? tr(lang, 'action_change_again')
      : tr(lang, 'action_change_ip');

  const warpExpanded = !warp.checking && warp.installed;
  const warpSubtitle = warpInstalling
    ? warpInstallPhase === 'installing'
      ? tr(lang, 'warp_phase_installing')
      : warpInstallPhase === 'initializing'
        ? tr(lang, 'warp_phase_initializing')
        : tr(lang, 'warp_phase_downloading')
    : warp.checking
      ? tr(lang, 'warp_checking')
      : !warp.installed
        ? tr(lang, 'warp_not_found')
        : warp.connected
          ? `${tr(lang, 'warp_connected')} · ${warp.mode.toUpperCase()}`
          : tr(lang, 'warp_disconnected');
  const maxHomeRows = warpExpanded ? 3 : 4;
  const visibleHistory = history.slice(0, 6);
  const gw = settings.zte_host || defaultGateway || '192.168.1.1';
  const now = new Date();
  const todayPrefix = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-${String(now.getDate()).padStart(2, '0')}`;
  const isLongIp = ip.ok && ip.ip.length > 15;

  const stateDotColor = changing
    ? 'bg-amber-500'
    : outcome === 'error'
      ? 'bg-rose-500'
      : 'bg-emerald-500';

  return (
    <div className="flex flex-1 flex-col justify-between px-4 pt-3.5 pb-2.5 min-h-0">
      <div className="flex flex-col gap-3 min-h-0 flex-1">
        {/* Hero Glass Stage */}
        <section
          className={`glass-hero relative overflow-hidden rounded-2xl p-4 transition-colors duration-300 ${
            changing
              ? 'ring-1 ring-amber-500/35'
              : outcome === 'changed'
                ? 'ring-1 ring-emerald-500/30'
                : outcome === 'error'
                  ? 'ring-1 ring-rose-500/30'
                  : ''
          }`}
        >
          {/* Specular ambient corner sheen */}
          <div
            aria-hidden="true"
            className={`pointer-events-none absolute -top-12 -right-12 h-32 w-32 rounded-full blur-2xl transition-colors duration-500 ${
              changing
                ? 'bg-amber-400/20 dark:bg-amber-400/15'
                : outcome === 'error'
                  ? 'bg-rose-400/20 dark:bg-rose-400/15'
                  : 'bg-emerald-400/18 dark:bg-emerald-400/12'
            }`}
          />

          {/* Top telemetry bar: live status + router session chip */}
          <div className="relative flex items-center justify-between gap-2">
            <div className="flex items-center gap-2 min-w-0">
              <span className="relative flex h-2 w-2 shrink-0">
                {changing && (
                  <span className="absolute inline-flex h-full w-full animate-ping rounded-full bg-amber-400 opacity-75" />
                )}
                <span className={`relative inline-flex h-2 w-2 rounded-full ${stateDotColor}`} />
              </span>
              <span className="truncate text-[13px] font-semibold text-slate-800 dark:text-slate-100">
                {tr(lang, titleKey)}
              </span>
            </div>

            {isRouterSessionMode(settings.reconnect_mode) && (
              <button
                type="button"
                disabled={changing || routerAutoLoginBusy}
                onClick={props.onRouterSessionClick}
                className={`inline-flex shrink-0 items-center gap-1.5 rounded-full px-2.5 py-1 text-[11px] font-semibold transition-all cursor-pointer disabled:opacity-60 disabled:cursor-not-allowed ${
                  routerAutoLoginBusy
                    ? 'bg-amber-500/12 text-amber-700 dark:text-amber-300 border border-amber-500/20'
                    : router.logged_in
                      ? 'bg-emerald-500/12 text-emerald-700 hover:bg-emerald-500/18 dark:text-emerald-300 border border-emerald-500/20'
                      : 'bg-amber-500/12 text-amber-700 hover:bg-amber-500/18 dark:text-amber-300 border border-amber-500/20'
                }`}
              >
                {routerAutoLoginBusy ? (
                  <Loader2 className="h-3 w-3 animate-spin" />
                ) : router.logged_in ? (
                  <ShieldCheck className="h-3 w-3" strokeWidth={2.2} />
                ) : (
                  <KeyRound className="h-3 w-3" strokeWidth={2.2} />
                )}
                <span>
                  {routerAutoLoginBusy
                    ? tr(lang, 'auto_login_busy')
                    : router.logged_in
                      ? tr(lang, 'zte_sess_on')
                      : tr(lang, 'zte_sess_off')}
                </span>
              </button>
            )}
          </div>

          {/* Center IP readout */}
          <div className="relative mt-3.5 flex items-center justify-between gap-2">
            <div className="min-w-0">
              <div className="text-[11px] font-medium text-slate-500 dark:text-slate-400">
                {tr(lang, 'current_ip_label')}
              </div>
              <div className="mt-0.5 h-10 flex items-center">
                {changing ? (
                  <div className="text-[28px] font-bold tracking-tight text-amber-600 dark:text-amber-400">
                    <RollingIp hint={ip.ok ? ip.ip : ''} />
                  </div>
                ) : (
                  <AnimatePresence mode="wait" initial={false}>
                    <motion.div
                      key={ip.loaded ? (ip.ok ? ip.ip : 'offline') : 'loading'}
                      initial={{ opacity: 0, y: 5 }}
                      animate={{ opacity: 1, y: 0 }}
                      exit={{ opacity: 0, y: -5 }}
                      transition={{ duration: 0.2 }}
                      className={`font-mono-num select-text font-bold tracking-tight text-slate-900 dark:text-white ${
                        isLongIp ? 'text-[17px] leading-tight break-all' : 'text-[28px]'
                      }`}
                    >
                      {!ip.loaded ? '---.---.---.---' : ip.ok ? ip.ip : tr(lang, 'offline')}
                    </motion.div>
                  </AnimatePresence>
                )}
              </div>
            </div>

            {changing ? (
              <div className="font-mono-num shrink-0 rounded-xl bg-amber-500/14 border border-amber-500/25 px-2.5 py-1 text-[13px] font-semibold text-amber-700 dark:text-amber-300">
                {elapsedSec.toFixed(1)}s
              </div>
            ) : (
              <div className="flex shrink-0 items-center gap-1.5 self-end pb-1">
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.92 }}
                  disabled={!ip.ok}
                  onClick={() => props.onCopyIp(ip.ip, true)}
                  title={tr(lang, 'tip_copy_ip')}
                  className="flex h-8 w-8 items-center justify-center rounded-xl bg-slate-900/[0.045] hover:bg-slate-900/[0.085] dark:bg-white/[0.06] dark:hover:bg-white/[0.12] border border-slate-900/[0.05] dark:border-white/[0.07] text-slate-600 dark:text-slate-300 transition-colors cursor-pointer disabled:opacity-40"
                >
                  <AnimatePresence mode="wait" initial={false}>
                    {copied ? (
                      <motion.span
                        key="ok"
                        initial={{ scale: 0.5, opacity: 0 }}
                        animate={{ scale: 1, opacity: 1 }}
                        exit={{ scale: 0.5, opacity: 0 }}
                        transition={{ duration: 0.14 }}
                        className="text-emerald-600 dark:text-emerald-400"
                      >
                        <Check className="h-4 w-4" strokeWidth={2.3} />
                      </motion.span>
                    ) : (
                      <motion.span
                        key="copy"
                        initial={{ scale: 0.7, opacity: 0 }}
                        animate={{ scale: 1, opacity: 1 }}
                        exit={{ scale: 0.7, opacity: 0 }}
                        transition={{ duration: 0.14 }}
                      >
                        <Copy className="h-3.5 w-3.5" strokeWidth={1.9} />
                      </motion.span>
                    )}
                  </AnimatePresence>
                </motion.button>
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.92 }}
                  disabled={ipRefreshing}
                  onClick={props.onRefreshIp}
                  title={tr(lang, 'tip_refresh_ip')}
                  className="flex h-8 w-8 items-center justify-center rounded-xl bg-slate-900/[0.045] hover:bg-slate-900/[0.085] dark:bg-white/[0.06] dark:hover:bg-white/[0.12] border border-slate-900/[0.05] dark:border-white/[0.07] text-slate-600 dark:text-slate-300 transition-colors cursor-pointer disabled:opacity-50"
                >
                  <RefreshCw className={`h-3.5 w-3.5 ${ipRefreshing ? 'animate-spin' : ''}`} strokeWidth={1.9} />
                </motion.button>
              </div>
            )}
          </div>

          {/* Location + signal bars + shortcut keycaps */}
          <div className="relative mt-2 flex items-center justify-between gap-2 text-[12px]">
            <div className="flex items-center gap-2 text-slate-600 dark:text-slate-300 min-w-0 flex-1">
              <span className="inline-flex items-center gap-1 min-w-0">
                <MapPin className="h-3.5 w-3.5 shrink-0 text-slate-400 dark:text-slate-500" strokeWidth={1.9} />
                <span className="truncate">{ip.ok && ip.colo_name ? ip.colo_name : '--'}</span>
              </span>
              {ip.ok && (
                <span className="inline-flex shrink-0 items-center gap-1.5 rounded-md bg-slate-900/[0.045] dark:bg-white/[0.06] px-1.5 py-0.5 text-[11px] font-mono-num text-slate-600 dark:text-slate-300">
                  <SignalBars latencyMs={ip.latency_ms} />
                  <span>{ip.latency_ms} ms</span>
                </span>
              )}
            </div>
            {!changing && settings.hotkey.length <= 16 && (
              <div className="shrink-0">
                <KeycapCombo combo={settings.hotkey} size="sm" />
              </div>
            )}
          </div>

          {/* Status note / result line */}
          <AnimatePresence>
            {statusNote && (
              <motion.p
                key={statusNote.text}
                title={statusNote.text}
                initial={{ opacity: 0, height: 0, marginTop: 0 }}
                animate={{ opacity: 1, height: 'auto', marginTop: 8 }}
                exit={{ opacity: 0, height: 0, marginTop: 0 }}
                className={`line-clamp-2 text-[11.5px] leading-snug font-medium ${
                  statusNote.isError ? 'text-rose-600 dark:text-rose-400' : 'text-slate-600 dark:text-slate-300'
                }`}
              >
                {statusNote.text}
              </motion.p>
            )}
          </AnimatePresence>

          {/* Primary Shift IP button */}
          <motion.button
            type="button"
            whileTap={changing ? undefined : { scale: 0.985 }}
            disabled={changing}
            onClick={props.onChangeIp}
            className={`relative mt-4 flex h-12 w-full items-center justify-center gap-2 overflow-hidden rounded-xl text-[14px] font-semibold transition-all ${
              changing
                ? 'cursor-wait bg-amber-500/12 border border-amber-500/30 text-amber-700 dark:text-amber-300'
                : 'glass-btn-primary cursor-pointer text-white'
            }`}
          >
            {changing ? (
              <>
                <Loader2 className="h-4 w-4 animate-spin" strokeWidth={2.2} />
                <span>{actionLabel}</span>
                <span className="pointer-events-none absolute inset-x-3 bottom-1.5 h-[3px] overflow-hidden rounded-full bg-amber-500/20">
                  <span className="animate-sweep block h-full w-1/3 rounded-full bg-amber-500" />
                </span>
              </>
            ) : (
              <>
                <RefreshCw className="h-4 w-4" strokeWidth={2.1} />
                <span>{actionLabel}</span>
              </>
            )}
          </motion.button>
        </section>

        {/* Cloudflare WARP Glass Card */}
        <section className="glass-card rounded-2xl px-4 py-3">
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2.5 min-w-0">
              <div
                className={`flex h-8 w-8 shrink-0 items-center justify-center rounded-xl border transition-colors ${
                  warp.connected || warpInstalling
                    ? 'bg-emerald-500/12 border-emerald-500/25 text-emerald-600 dark:text-emerald-400'
                    : 'bg-slate-900/[0.045] dark:bg-white/[0.06] border-slate-900/[0.06] dark:border-white/[0.08] text-slate-600 dark:text-slate-300'
                }`}
              >
                <Cloud className="h-4 w-4" strokeWidth={1.9} />
              </div>
              <div className="min-w-0">
                <div className="text-[13px] font-semibold text-slate-900 dark:text-slate-100 leading-tight">
                  Cloudflare WARP
                </div>
                <div
                  className={`truncate text-[11.5px] mt-0.5 ${
                    warp.connected || warpInstalling
                      ? 'text-emerald-600 dark:text-emerald-400 font-medium'
                      : 'text-slate-500 dark:text-slate-400'
                  }`}
                >
                  {warpSubtitle}
                </div>
              </div>
            </div>

            {!warp.checking &&
              (!warp.installed ? (
                <div className="flex shrink-0 items-center gap-1.5">
                  <motion.button
                    type="button"
                    whileTap={warpInstalling ? undefined : { scale: 0.96 }}
                    disabled={warpInstalling}
                    onClick={props.onInstallWarp}
                    className={`inline-flex shrink-0 items-center gap-1.5 rounded-xl border px-3 py-1.5 text-[12px] font-semibold transition-colors ${
                      warpInstalling
                        ? 'cursor-wait bg-emerald-500/10 border-emerald-500/25 text-emerald-700 dark:text-emerald-300'
                        : 'cursor-pointer bg-emerald-600/10 hover:bg-emerald-600/18 border-emerald-600/25 text-emerald-700 dark:bg-emerald-500/14 dark:hover:bg-emerald-500/22 dark:border-emerald-400/25 dark:text-emerald-300'
                    }`}
                  >
                    {warpInstalling ? (
                      <Loader2 className="h-3.5 w-3.5 animate-spin" strokeWidth={2.2} />
                    ) : (
                      <Download className="h-3.5 w-3.5" strokeWidth={2.1} />
                    )}
                    <span>{tr(lang, warpInstalling ? 'installing_warp' : 'install_warp')}</span>
                  </motion.button>
                  {!warpInstalling && (
                    <button
                      type="button"
                      onClick={props.onDownloadWarp}
                      title={tr(lang, 'tip_warp_website')}
                      aria-label={tr(lang, 'tip_warp_website')}
                      className="flex h-8 w-8 shrink-0 items-center justify-center rounded-xl bg-slate-900/[0.045] hover:bg-slate-900/[0.085] dark:bg-white/[0.06] dark:hover:bg-white/[0.12] border border-slate-900/[0.06] dark:border-white/[0.08] text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-100 transition-colors cursor-pointer"
                    >
                      <ExternalLink className="h-3.5 w-3.5" strokeWidth={1.9} />
                    </button>
                  )}
                </div>
              ) : (
                <GlassSwitch checked={warp.connected} disabled={warpBusy} onChange={props.onToggleWarp} />
              ))}
          </div>

          {warpExpanded && (
            <div className="mt-3">
              <SegmentedControl
                id="warp-mode-thumb"
                compact
                options={WARP_OPTIONS}
                value={warp.mode}
                disabled={warpBusy}
                onChange={props.onSetWarpMode}
              />
            </div>
          )}
        </section>

        {/* IP History Glass Card */}
        <section className="glass-card flex flex-1 flex-col rounded-2xl p-3.5 min-h-0">
          <div className="flex items-center justify-between px-0.5 pb-2">
            <div className="flex items-center gap-2">
              <span className="text-[12.5px] font-semibold text-slate-800 dark:text-slate-100">
                {tr(lang, 'history_title')}
              </span>
              {history.length > 0 && (
                <span className="font-mono-num rounded-md bg-slate-900/[0.055] dark:bg-white/[0.08] px-1.5 py-0.5 text-[10.5px] font-semibold text-slate-500 dark:text-slate-400">
                  {history.length}
                </span>
              )}
            </div>

            {history.length > 0 && (
              <div className="flex items-center gap-3 text-[11.5px] font-semibold">
                {history.length > maxHomeRows && (
                  <button
                    type="button"
                    onClick={props.onOpenHistory}
                    className="text-emerald-700 hover:text-emerald-600 dark:text-emerald-400 dark:hover:text-emerald-300 transition-colors cursor-pointer"
                  >
                    {tr(lang, 'view_all')} ({history.length})
                  </button>
                )}
                <button
                  type="button"
                  onClick={props.onRequestClearHistory}
                  className="text-slate-400 hover:text-rose-600 dark:text-slate-500 dark:hover:text-rose-400 transition-colors cursor-pointer"
                >
                  {tr(lang, 'clear_history')}
                </button>
              </div>
            )}
          </div>

          {history.length === 0 ? (
            <div className="flex flex-1 flex-col items-center justify-center text-center py-3">
              <div className="flex h-11 w-11 items-center justify-center rounded-2xl bg-slate-900/[0.045] dark:bg-white/[0.06] border border-slate-900/[0.06] dark:border-white/[0.08] shadow-[inset_0_1px_0_rgba(255,255,255,0.6)] dark:shadow-[inset_0_1px_0_rgba(255,255,255,0.06)] text-slate-400 dark:text-slate-500">
                <Clock className="h-5 w-5" strokeWidth={1.7} />
              </div>
              <p className="mt-2.5 text-[12.5px] font-semibold text-slate-700 dark:text-slate-200">
                {tr(lang, 'history_empty')}
              </p>
              <p className="mt-0.5 max-w-[240px] text-[11.5px] text-slate-500 dark:text-slate-400">
                {tr(lang, 'history_empty_hint')}
              </p>
            </div>
          ) : (
            <div className="thin-scroll flex flex-1 min-h-0 flex-col gap-1 overflow-y-auto pr-0.5">
              <AnimatePresence initial={false}>
                {visibleHistory.map((row) => {
                  const sameIp = Boolean(row.previous_ip) && row.previous_ip === row.ip;
                  const time = formatRowTime(row.created_at, todayPrefix);
                  return (
                    <motion.button
                      key={row.id}
                      layout
                      initial={{ opacity: 0, y: -6 }}
                      animate={{ opacity: 1, y: 0 }}
                      exit={{ opacity: 0, height: 0 }}
                      type="button"
                      onClick={() => props.onCopyIp(row.ip, false)}
                      title={
                        row.previous_ip && row.previous_ip !== row.ip
                          ? `${row.previous_ip} → ${row.ip} (${row.created_at.slice(5, 16)})`
                          : row.created_at
                      }
                      className="group flex h-9 shrink-0 w-full items-center justify-between gap-2 rounded-xl px-2.5 bg-slate-900/[0.025] hover:bg-slate-900/[0.06] dark:bg-white/[0.03] dark:hover:bg-white/[0.08] border border-transparent hover:border-slate-900/[0.06] dark:hover:border-white/[0.08] transition-all cursor-pointer"
                    >
                      <span className="flex items-center gap-1.5 min-w-0">
                        <span className="font-mono-num truncate text-[13px] font-semibold text-slate-800 dark:text-slate-100">
                          {row.ip}
                        </span>
                        {sameIp && (
                          <span
                            title={tr(lang, 'same_ip_tip')}
                            className="font-mono-num shrink-0 rounded bg-amber-500/15 px-1 text-[10px] font-bold text-amber-700 dark:text-amber-300"
                          >
                            =
                          </span>
                        )}
                        <Copy className="h-3 w-3 shrink-0 text-slate-400 opacity-0 group-hover:opacity-100 transition-opacity" />
                      </span>
                      <span className="flex items-center gap-2 shrink-0">
                        <span className="font-mono-num rounded-md bg-emerald-500/12 px-1.5 py-0.5 text-[11px] font-semibold text-emerald-700 dark:text-emerald-300">
                          {row.duration_sec.toFixed(1)}s
                        </span>
                        <span className="font-mono-num text-[11px] text-slate-400 dark:text-slate-500">{time}</span>
                      </span>
                    </motion.button>
                  );
                })}
              </AnimatePresence>
            </div>
          )}
        </section>
      </div>

      {/* Bottom Glass Status Bar */}
      <footer className="mt-2.5 flex items-center justify-between px-1 text-[11px] font-mono-num text-slate-500 dark:text-slate-400">
        <span className="inline-flex items-center gap-1.5">
          <span className={`h-1.5 w-1.5 rounded-full ${ip.ok ? 'bg-emerald-500' : 'bg-slate-400'}`} />
          <span>Gateway {gw}</span>
        </span>
        <span>v{version}</span>
      </footer>
    </div>
  );
}
