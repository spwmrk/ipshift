import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import type { HistoryRow, ProgressEvent, RouterStatus, Snapshot, ThemeMode } from './types';

export const api = {
  getSnapshot: () => invoke<Snapshot>('get_snapshot'),
  checkIp: () => invoke<Record<string, unknown>>('check_ip'),
  warpStatus: () => invoke<Record<string, unknown>>('warp_status'),
  warpToggle: (enable: boolean) =>
    invoke<{ warp: Record<string, unknown>; ip: Record<string, unknown> }>('warp_toggle', { enable }),
  warpSetMode: (mode: string) => invoke<Record<string, unknown>>('warp_set_mode', { mode }),
  warpInstall: () =>
    invoke<{
      ok: boolean;
      cancelled?: boolean;
      reboot_required?: boolean;
      error?: string;
      warp?: Record<string, unknown>;
    }>('warp_install'),
  changeIp: (method: string) => invoke<{ started: boolean; error?: string }>('change_ip', { method }),
  getCaptcha: () => invoke<{ ok: boolean; image_data_url?: string; error?: string }>('get_captcha'),
  routerLogin: (code: string) =>
    invoke<{ ok: boolean; error?: string; zte?: RouterStatus }>('router_login', { code }),
  routerAutoLogin: () => invoke<{ ok: boolean; error?: string; zte?: RouterStatus }>('router_auto_login'),
  routerLogout: () => invoke<{ ok: boolean; error?: string; zte?: RouterStatus }>('router_logout'),
  updateSettings: (updates: Record<string, unknown>) =>
    invoke<{
      ok: boolean;
      settings: Record<string, unknown>;
      hotkey_error: string;
      error: string;
      router?: RouterStatus;
    }>('update_settings', { updates }),
  scanUpnp: () =>
    invoke<{ devices: Array<{ friendly_name?: string }>; default_gateway: string }>('scan_upnp'),
  clearHistory: () => invoke<{ ok: boolean; deleted: number }>('clear_history'),
  openUrl: (url: string) => invoke<boolean>('open_url', { url }),
  setWindowTheme: (theme: ThemeMode) => invoke<void>('set_window_theme', { theme }),
  showWindow: () => invoke<void>('show_window'),
};

export const winApi = {
  show: () => getCurrentWindow().show(),
  minimize: () => getCurrentWindow().minimize(),
  close: () => getCurrentWindow().close(),
  startDragging: () => getCurrentWindow().startDragging(),
};

export async function subscribeEvents(handlers: {
  onProgress: (ev: ProgressEvent) => void;
  onIpUpdate: (raw: Record<string, unknown>) => void;
  onHistoryAdded: (row: HistoryRow) => void;
  onRouterUpdate: (status: RouterStatus) => void;
  onWarpUpdate: (raw: Record<string, unknown>) => void;
  onWarpInstallPhase: (phase: string) => void;
}): Promise<() => void> {
  const unlisteners: UnlistenFn[] = await Promise.all([
    listen<ProgressEvent>('progress', (e) => handlers.onProgress(e.payload)),
    listen<Record<string, unknown>>('ip_update', (e) => handlers.onIpUpdate(e.payload)),
    listen<HistoryRow>('history_added', (e) => handlers.onHistoryAdded(e.payload)),
    listen<RouterStatus>('zte_update', (e) => handlers.onRouterUpdate(e.payload)),
    listen<Record<string, unknown>>('warp_update', (e) => handlers.onWarpUpdate(e.payload)),
    listen<string>('warp_install_phase', (e) => handlers.onWarpInstallPhase(e.payload)),
  ]);
  return () => {
    for (const unlisten of unlisteners) unlisten();
  };
}
