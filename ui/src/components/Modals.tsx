import { useEffect, useRef, type RefObject } from 'react';
import { AnimatePresence, motion } from 'framer-motion';
import { AlertTriangle, Loader2, RefreshCw, X } from 'lucide-react';
import { tr } from '../i18n';
import type { Lang } from '../types';

function useFocusTrap(open: boolean, containerRef: RefObject<HTMLDivElement | null>) {
  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Tab' || !containerRef.current) return;
      const focusables = containerRef.current.querySelectorAll<HTMLElement>(
        'button:not(:disabled), input:not(:disabled), [tabindex]:not([tabindex="-1"])',
      );
      if (focusables.length === 0) return;
      const first = focusables[0];
      const last = focusables[focusables.length - 1];
      if (e.shiftKey && document.activeElement === first) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first.focus();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [open, containerRef]);
}

interface CaptchaModalProps {
  open: boolean;
  lang: Lang;
  loading: boolean;
  submitting: boolean;
  imageUrl: string;
  code: string;
  error: string;
  autoBlocked: boolean;
  onCodeChange: (v: string) => void;
  onRefresh: () => void;
  onOpenSettings: () => void;
  onSubmit: () => void;
  onClose: () => void;
}

export function CaptchaModal(props: CaptchaModalProps) {
  const inputRef = useRef<HTMLInputElement>(null);
  const dialogRef = useRef<HTMLDivElement>(null);
  useFocusTrap(props.open, dialogRef);

  useEffect(() => {
    if (props.open && !props.loading) {
      inputRef.current?.focus();
    }
  }, [props.open, props.loading]);

  return (
    <AnimatePresence>
      {props.open && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.16 }}
          onClick={props.onClose}
          className="fixed inset-x-0 top-11 bottom-0 z-40 flex items-center justify-center bg-slate-950/38 backdrop-blur-md p-5"
        >
          <motion.div
            ref={dialogRef}
            role="dialog"
            aria-modal="true"
            initial={{ opacity: 0, scale: 0.95, y: 8 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.96, y: 6 }}
            transition={{ type: 'spring', stiffness: 460, damping: 32 }}
            onClick={(e) => e.stopPropagation()}
            className="glass-hero w-full max-w-[360px] rounded-2xl p-5 space-y-3.5"
          >
            <div className="flex items-center justify-between">
              <h2 className="text-[15px] font-semibold text-slate-900 dark:text-white">
                {tr(props.lang, 'zte_login_title')}
              </h2>
              <button
                type="button"
                aria-label="Close"
                onClick={props.onClose}
                className="flex h-7 w-7 items-center justify-center rounded-lg text-slate-400 hover:bg-slate-900/[0.06] hover:text-slate-800 dark:hover:bg-white/[0.08] dark:hover:text-white transition-colors cursor-pointer"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <p className="text-[12px] leading-relaxed text-slate-500 dark:text-slate-400">
              {tr(props.lang, 'zte_login_desc')}
            </p>

            {props.autoBlocked && (
              <div className="flex items-start gap-2 rounded-xl bg-amber-500/12 border border-amber-500/25 p-2.5 text-[11.5px] text-amber-800 dark:text-amber-300">
                <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                <span>{tr(props.lang, 'auto_blocked_hint')}</span>
              </div>
            )}

            <div className="flex items-center gap-2 rounded-xl bg-slate-900/[0.045] dark:bg-black/30 p-2 border border-slate-900/[0.06] dark:border-white/[0.08]">
              <div className="flex h-11 flex-1 items-center justify-center overflow-hidden rounded-lg bg-white border border-slate-200">
                {props.loading ? (
                  <span className="inline-flex items-center gap-1.5 text-[11.5px] text-slate-500">
                    <Loader2 className="h-3.5 w-3.5 animate-spin" />
                    {tr(props.lang, 'captcha_loading')}
                  </span>
                ) : props.imageUrl ? (
                  <img src={props.imageUrl} alt="Validate Code" className="max-h-10 max-w-full object-contain" />
                ) : null}
              </div>
              <button
                type="button"
                disabled={props.loading}
                onClick={props.onRefresh}
                className="inline-flex h-11 items-center gap-1.5 rounded-lg bg-white/80 hover:bg-white dark:bg-white/[0.08] dark:hover:bg-white/[0.14] border border-slate-900/10 dark:border-white/10 px-3 text-[12px] font-semibold text-slate-700 dark:text-slate-200 transition-colors cursor-pointer disabled:opacity-50"
              >
                <RefreshCw className={`h-3.5 w-3.5 ${props.loading ? 'animate-spin' : ''}`} />
                <span>{tr(props.lang, 'refresh_captcha')}</span>
              </button>
            </div>

            <div>
              <label className="block mb-1 text-[11.5px] font-semibold text-slate-700 dark:text-slate-300">
                {tr(props.lang, 'captcha_label')}
              </label>
              <input
                ref={inputRef}
                type="text"
                value={props.code}
                disabled={props.submitting}
                onChange={(e) => props.onCodeChange(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' && !props.submitting) props.onSubmit();
                }}
                placeholder={tr(props.lang, 'captcha_placeholder')}
                className="glass-input font-mono-num h-10 w-full rounded-xl px-3 text-[14px] text-slate-900 dark:text-white placeholder:text-slate-400"
              />
            </div>

            {props.error && <p className="text-[11.5px] font-semibold text-rose-600 dark:text-rose-400">{props.error}</p>}

            <div className="flex items-center justify-between pt-1">
              <button
                type="button"
                onClick={props.onOpenSettings}
                className="h-9 rounded-xl bg-slate-900/[0.05] hover:bg-slate-900/[0.09] dark:bg-white/[0.07] dark:hover:bg-white/[0.12] px-3.5 text-[12px] font-semibold text-slate-700 dark:text-slate-200 transition-colors cursor-pointer"
              >
                {tr(props.lang, 'edit_router_cred')}
              </button>
              <button
                type="button"
                disabled={props.submitting}
                onClick={props.onSubmit}
                className="glass-btn-primary inline-flex h-9 items-center gap-1.5 rounded-xl px-5 text-[12.5px] font-semibold text-white cursor-pointer disabled:opacity-60"
              >
                {props.submitting && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
                <span>{tr(props.lang, 'confirm_login')}</span>
              </button>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}

export function ConfirmModal({
  open,
  title,
  body,
  cancelLabel,
  confirmLabel,
  onCancel,
  onConfirm,
}: {
  open: boolean;
  title: string;
  body: string;
  cancelLabel: string;
  confirmLabel: string;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  const dialogRef = useRef<HTMLDivElement>(null);
  const cancelRef = useRef<HTMLButtonElement>(null);
  useFocusTrap(open, dialogRef);

  useEffect(() => {
    if (open) cancelRef.current?.focus();
  }, [open]);

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.14 }}
          onClick={onCancel}
          className="fixed inset-x-0 top-11 bottom-0 z-40 flex items-center justify-center bg-slate-950/38 backdrop-blur-md p-6"
        >
          <motion.div
            ref={dialogRef}
            role="dialog"
            aria-modal="true"
            initial={{ opacity: 0, scale: 0.95, y: 6 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.96, y: 4 }}
            transition={{ type: 'spring', stiffness: 480, damping: 34 }}
            onClick={(e) => e.stopPropagation()}
            className="glass-hero w-full max-w-[320px] rounded-2xl p-5"
          >
            <h3 className="text-[15px] font-semibold text-slate-900 dark:text-white">{title}</h3>
            <p className="mt-1.5 text-[12.5px] text-slate-600 dark:text-slate-300">{body}</p>
            <div className="mt-5 flex justify-end gap-2">
              <button
                ref={cancelRef}
                type="button"
                onClick={onCancel}
                className="h-9 rounded-xl bg-slate-900/[0.05] hover:bg-slate-900/[0.09] dark:bg-white/[0.07] dark:hover:bg-white/[0.12] px-4 text-[12.5px] font-semibold text-slate-700 dark:text-slate-200 transition-colors cursor-pointer"
              >
                {cancelLabel}
              </button>
              <button
                type="button"
                onClick={onConfirm}
                className="h-9 rounded-xl bg-rose-600 hover:bg-rose-700 px-4 text-[12.5px] font-semibold text-white shadow-[0_4px_12px_rgba(225,29,72,0.35)] transition-colors cursor-pointer"
              >
                {confirmLabel}
              </button>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
