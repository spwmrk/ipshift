import { AnimatePresence, motion } from 'framer-motion';
import { ArrowLeft, Minus, Moon, Power, Settings, Sun, X } from 'lucide-react';
import { winApi } from '../api';
import { modeShortLabel, tr } from '../i18n';
import type { ActiveView, Lang, ThemeMode } from '../types';

interface TitleBarProps {
  view: ActiveView;
  lang: Lang;
  theme: ThemeMode;
  mode: string;
  onBack: () => void;
  onOpenSettings: () => void;
  onToggleTheme: () => void;
}

export function TitleBar({ view, lang, theme, mode, onBack, onOpenSettings, onToggleTheme }: TitleBarProps) {
  const isHome = view === 'home';
  const title = view === 'settings' ? tr(lang, 'settings_title') : tr(lang, 'history_title');

  return (
    <header
      data-tauri-drag-region
      className="relative z-30 flex h-11 shrink-0 items-center justify-between gap-2 px-3 border-b border-slate-900/[0.06] dark:border-white/[0.07] bg-white/50 dark:bg-slate-900/40 backdrop-blur-xl"
    >
      <div className="flex shrink-0 items-center gap-2" data-tauri-drag-region>
        {isHome ? (
          <>
            <div className="pointer-events-none flex h-6 w-6 items-center justify-center rounded-lg bg-gradient-to-b from-emerald-500 to-emerald-600 text-white shadow-[inset_0_1px_0_rgba(255,255,255,0.35),0_2px_6px_rgba(16,185,129,0.35)]">
              <Power className="h-3.5 w-3.5" strokeWidth={2.3} />
            </div>
            <span className="pointer-events-none text-[13px] font-semibold tracking-tight text-slate-900 dark:text-slate-100">
              IPShift
            </span>
          </>
        ) : (
          <button
            type="button"
            onClick={onBack}
            className="flex items-center gap-1.5 rounded-lg px-2 py-1 text-slate-700 hover:bg-slate-900/[0.06] hover:text-slate-950 dark:text-slate-300 dark:hover:bg-white/[0.08] dark:hover:text-white transition-colors cursor-pointer"
          >
            <ArrowLeft className="h-4 w-4" strokeWidth={1.85} />
            <span className="text-[13px] font-semibold">{title}</span>
          </button>
        )}
      </div>

      {isHome && (
        <div className="flex min-w-0 flex-1 justify-center px-1" data-tauri-drag-region>
          <div className="pointer-events-none flex max-w-full items-center rounded-full bg-slate-900/[0.045] dark:bg-white/[0.06] px-2.5 py-0.5 border border-slate-900/[0.05] dark:border-white/[0.07]">
            <span className="truncate text-[11px] font-medium text-slate-600 dark:text-slate-300">
              {modeShortLabel(mode)}
            </span>
          </div>
        </div>
      )}

      <div className="flex shrink-0 items-center gap-0.5">
        {isHome && (
          <>
            <button
              type="button"
              onClick={onToggleTheme}
              title={tr(lang, 'tip_theme')}
              className="flex h-7 w-7 items-center justify-center rounded-lg text-slate-600 hover:bg-slate-900/[0.06] hover:text-slate-900 dark:text-slate-300 dark:hover:bg-white/[0.08] dark:hover:text-white transition-colors cursor-pointer"
            >
              <AnimatePresence mode="wait" initial={false}>
                <motion.span
                  key={theme}
                  initial={{ rotate: -45, opacity: 0, scale: 0.75 }}
                  animate={{ rotate: 0, opacity: 1, scale: 1 }}
                  exit={{ rotate: 45, opacity: 0, scale: 0.75 }}
                  transition={{ duration: 0.16 }}
                  className="flex items-center justify-center"
                >
                  {theme === 'light' ? (
                    <Moon className="h-3.5 w-3.5" strokeWidth={1.9} />
                  ) : (
                    <Sun className="h-3.5 w-3.5" strokeWidth={1.9} />
                  )}
                </motion.span>
              </AnimatePresence>
            </button>
            <button
              type="button"
              onClick={onOpenSettings}
              title={tr(lang, 'tip_settings')}
              className="flex h-7 w-7 items-center justify-center rounded-lg text-slate-600 hover:bg-slate-900/[0.06] hover:text-slate-900 dark:text-slate-300 dark:hover:bg-white/[0.08] dark:hover:text-white transition-colors cursor-pointer"
            >
              <Settings className="h-3.5 w-3.5" strokeWidth={1.9} />
            </button>
            <div className="mx-1 h-3.5 w-px bg-slate-900/10 dark:bg-white/10" />
          </>
        )}

        <button
          type="button"
          onClick={() => void winApi.minimize()}
          aria-label="Minimize"
          className="flex h-7 w-7 items-center justify-center rounded-lg text-slate-500 hover:bg-slate-900/[0.06] hover:text-slate-900 dark:text-slate-400 dark:hover:bg-white/[0.08] dark:hover:text-white transition-colors cursor-pointer"
        >
          <Minus className="h-3.5 w-3.5" strokeWidth={2} />
        </button>
        <button
          type="button"
          onClick={() => void winApi.close()}
          aria-label="Close"
          className="flex h-7 w-7 items-center justify-center rounded-lg text-slate-500 hover:bg-rose-500 hover:text-white dark:text-slate-400 dark:hover:bg-rose-500/90 dark:hover:text-white transition-colors cursor-pointer"
        >
          <X className="h-3.5 w-3.5" strokeWidth={2} />
        </button>
      </div>
    </header>
  );
}
