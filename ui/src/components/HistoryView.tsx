import { Clock, Copy, Trash2 } from 'lucide-react';
import { tr } from '../i18n';
import type { HistoryRow, Lang } from '../types';

interface HistoryViewProps {
  lang: Lang;
  history: HistoryRow[];
  onCopyIp: (ip: string) => void;
  onRequestClear: () => void;
  onClose: () => void;
}

export function HistoryView({ lang, history, onCopyIp, onRequestClear, onClose }: HistoryViewProps) {
  return (
    <div className="flex flex-1 flex-col min-h-0">
      <div className="thin-scroll flex-1 overflow-y-auto px-4 py-3.5">
        {history.length === 0 ? (
          <div className="glass-card flex h-48 flex-col items-center justify-center rounded-2xl text-center">
            <Clock className="h-6 w-6 text-slate-400" strokeWidth={1.7} />
            <p className="mt-2 text-[13px] font-medium text-slate-500 dark:text-slate-400">
              {tr(lang, 'history_empty')}
            </p>
          </div>
        ) : (
          <div className="glass-card rounded-2xl p-2 space-y-1">
            {history.map((row) => {
              const sameIp = Boolean(row.previous_ip) && row.previous_ip === row.ip;
              const stamp = row.created_at.slice(5, 16) || row.created_at;
              return (
                <button
                  key={row.id}
                  type="button"
                  onClick={() => onCopyIp(row.ip)}
                  title={row.previous_ip && row.previous_ip !== row.ip ? `${row.previous_ip} → ${row.ip}` : undefined}
                  className="group flex h-10 w-full items-center justify-between gap-2 rounded-xl px-3 bg-slate-900/[0.02] hover:bg-slate-900/[0.06] dark:bg-white/[0.025] dark:hover:bg-white/[0.08] transition-colors cursor-pointer"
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
                  <span className="flex items-center gap-2.5 shrink-0">
                    <span className="font-mono-num rounded-md bg-emerald-500/12 px-1.5 py-0.5 text-[11px] font-semibold text-emerald-700 dark:text-emerald-300">
                      {row.duration_sec.toFixed(1)}s
                    </span>
                    <span className="font-mono-num text-[11px] text-slate-400 dark:text-slate-500">{stamp}</span>
                  </span>
                </button>
              );
            })}
          </div>
        )}
      </div>

      <footer className="flex h-14 shrink-0 items-center justify-between px-4 border-t border-slate-900/[0.06] dark:border-white/[0.07] bg-white/45 dark:bg-slate-900/40 backdrop-blur-xl">
        {history.length > 0 ? (
          <button
            type="button"
            onClick={onRequestClear}
            className="inline-flex h-9 items-center gap-1.5 rounded-xl bg-rose-500/10 hover:bg-rose-500/18 border border-rose-500/20 px-3.5 text-[12.5px] font-semibold text-rose-600 dark:text-rose-400 transition-colors cursor-pointer"
          >
            <Trash2 className="h-3.5 w-3.5" />
            <span>{tr(lang, 'clear_history')}</span>
          </button>
        ) : (
          <span />
        )}
        <button
          type="button"
          onClick={onClose}
          className="h-9 rounded-xl bg-slate-900/[0.05] hover:bg-slate-900/[0.09] dark:bg-white/[0.07] dark:hover:bg-white/[0.12] border border-slate-900/[0.06] dark:border-white/[0.08] px-4 text-[12.5px] font-semibold text-slate-700 dark:text-slate-200 transition-colors cursor-pointer"
        >
          {tr(lang, 'close')}
        </button>
      </footer>
    </div>
  );
}
