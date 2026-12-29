import { useEffect, useState } from 'react';
import { motion } from 'framer-motion';

export function SegmentedControl<T extends string>({
  id,
  options,
  value,
  onChange,
  disabled,
  compact,
}: {
  id: string;
  options: ReadonlyArray<{ value: T; label: string }>;
  value: T;
  onChange: (next: T) => void;
  disabled?: boolean;
  compact?: boolean;
}) {
  return (
    <div
      className={`relative grid rounded-xl bg-slate-900/[0.055] dark:bg-black/35 p-0.5 border border-slate-900/[0.05] dark:border-white/[0.06] ${
        disabled ? 'opacity-60 pointer-events-none' : ''
      }`}
      style={{ gridTemplateColumns: `repeat(${options.length}, minmax(0, 1fr))` }}
    >
      {options.map((opt) => {
        const active = opt.value === value;
        return (
          <button
            key={opt.value}
            type="button"
            onClick={() => {
              if (!active && !disabled) onChange(opt.value);
            }}
            className={`relative z-10 flex items-center justify-center rounded-[9px] font-medium transition-colors cursor-pointer ${
              compact ? 'h-[30px] px-2 text-[11.5px]' : 'h-[30px] px-2.5 text-[12px]'
            } ${
              active
                ? 'text-slate-900 dark:text-white font-semibold'
                : 'text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200'
            }`}
          >
            {active && (
              <motion.span
                layoutId={id}
                transition={{ type: 'spring', stiffness: 520, damping: 36 }}
                className="absolute inset-0 -z-10 rounded-[9px] bg-white dark:bg-slate-700/80 border border-slate-900/[0.06] dark:border-white/[0.1] shadow-[0_1px_3px_rgba(15,23,42,0.08),inset_0_1px_0_rgba(255,255,255,0.8)] dark:shadow-[0_2px_6px_rgba(0,0,0,0.35),inset_0_1px_0_rgba(255,255,255,0.08)]"
              />
            )}
            <span className="truncate">{opt.label}</span>
          </button>
        );
      })}
    </div>
  );
}

export function GlassSwitch({
  checked,
  onChange,
  disabled,
}: {
  checked: boolean;
  onChange: () => void;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      disabled={disabled}
      onClick={onChange}
      className={`relative inline-flex h-[24px] w-[42px] shrink-0 items-center rounded-full p-0.5 transition-colors duration-200 cursor-pointer disabled:opacity-55 ${
        checked
          ? 'bg-emerald-600 dark:bg-emerald-500 shadow-[inset_0_1px_2px_rgba(0,0,0,0.16)]'
          : 'bg-slate-300/90 dark:bg-slate-700/80 shadow-[inset_0_1px_2px_rgba(0,0,0,0.12)]'
      }`}
    >
      <motion.span
        layout
        transition={{ type: 'spring', stiffness: 560, damping: 34 }}
        className={`block h-5 w-5 rounded-full bg-white shadow-[0_1px_3px_rgba(0,0,0,0.22)] ${
          checked ? 'ml-auto' : 'ml-0'
        }`}
      />
    </button>
  );
}

export function KeycapCombo({ combo, size = 'md' }: { combo: string; size?: 'sm' | 'md' }) {
  const parts = combo
    .split('+')
    .map((p) => p.trim())
    .filter(Boolean);
  return (
    <span className="inline-flex flex-wrap items-center gap-1">
      {parts.map((part, idx) => (
        <span key={`${part}-${idx}`} className="inline-flex items-center gap-1">
          {idx > 0 && <span className="text-[10px] text-slate-400 dark:text-slate-500">+</span>}
          <kbd
            className={`glass-keycap font-mono-num inline-flex items-center justify-center rounded-md font-semibold text-slate-700 dark:text-slate-200 ${
              size === 'sm' ? 'h-5 min-w-[20px] px-1.5 text-[10px]' : 'h-6 min-w-[26px] px-2 text-[11px]'
            }`}
          >
            {part}
          </kbd>
        </span>
      ))}
    </span>
  );
}

export function SignalBars({ latencyMs }: { latencyMs: number }) {
  const level = latencyMs <= 0 ? 0 : latencyMs <= 85 ? 3 : latencyMs <= 180 ? 2 : 1;
  const activeColor =
    level === 3
      ? 'bg-emerald-500 dark:bg-emerald-400'
      : level === 2
        ? 'bg-amber-500 dark:bg-amber-400'
        : 'bg-rose-500 dark:bg-rose-400';
  return (
    <span className="inline-flex items-end gap-[2px] h-3" aria-hidden="true">
      {[5, 8, 11].map((h, i) => (
        <span
          key={h}
          style={{ height: `${h}px` }}
          className={`w-[2.5px] rounded-full transition-colors ${
            i < level ? activeColor : 'bg-slate-300/80 dark:bg-slate-600/70'
          }`}
        />
      ))}
    </span>
  );
}

export function RollingIp({ hint }: { hint: string }) {
  const [text, setText] = useState('---.---.---.---');

  useEffect(() => {
    const parts = hint.split('.');
    const widths =
      parts.length === 4 && parts.every((p) => /^\d{1,3}$/.test(p)) ? parts.map((p) => p.length) : [3, 2, 2, 3];
    const start = performance.now();
    const rates = [140, 100, 75, 55];

    const tick = () => {
      const elapsed = performance.now() - start;
      const octets = widths.map((w, i) => {
        const step = Math.floor(elapsed / rates[i]);
        const n = ((step * 37 + (i + 1) * 97) % (w === 3 ? 155 : w === 2 ? 90 : 9)) + (w === 3 ? 100 : w === 2 ? 10 : 1);
        return String(n);
      });
      setText(octets.join('.'));
    };

    tick();
    const id = window.setInterval(tick, 55);
    return () => window.clearInterval(id);
  }, [hint]);

  return <span className="font-mono-num">{text}</span>;
}
