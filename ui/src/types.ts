export type Lang = 'th' | 'en';
export type ThemeMode = 'light' | 'dark';
export type ActiveView = 'home' | 'settings' | 'history';
export type Outcome = 'changed' | 'same' | 'error' | null;

export interface RouterStatus {
  host: string;
  logged_in: boolean;
  auto_blocked?: boolean;
}

export interface IpState {
  loaded: boolean;
  ok: boolean;
  ip: string;
  colo: string;
  colo_name: string;
  latency_ms: number;
  error?: string;
}

export interface WarpState {
  checking: boolean;
  installed: boolean;
  connected: boolean;
  mode: string;
  error: string;
}

export interface HistoryRow {
  id: number;
  ip: string;
  previous_ip: string;
  colo: string;
  loc: string;
  latency_ms: number;
  duration_sec: number;
  method: string;
  created_at: string;
}

export interface SettingsData {
  language: Lang;
  theme: ThemeMode;
  autostart: boolean;
  hotkey: string;
  reconnect_mode: string;
  zte_host: string;
  zte_user: string;
  zte_pass_set: boolean;
  router_fallback_url: string;
  router_fallback_method: 'POST' | 'GET';
  router_fallback_user: string;
  router_fallback_pass_set: boolean;
}

export interface ProgressEvent {
  phase: string;
  message: string;
  changing: boolean;
  ip?: string;
  changed?: boolean | null;
  elapsed?: number;
  rounds?: number;
  pending_method?: string;
}

export interface Snapshot {
  router: RouterStatus;
  default_gateway: string;
  settings: Record<string, unknown>;
  hotkey_error: string;
  history: HistoryRow[];
  changing: boolean;
  version: string;
}

export function parseSettings(raw: Record<string, unknown>, defaultGateway: string): SettingsData {
  const str = (k: string, fallback = '') => (typeof raw[k] === 'string' ? (raw[k] as string) : fallback);
  const bool = (k: string) => raw[k] === true;
  const host = str('zte_host') || defaultGateway || '192.168.1.1';
  const method = str('router_fallback_method', 'POST').toUpperCase() === 'GET' ? 'GET' : 'POST';
  const hotkey = str('hotkey', 'Ctrl+Alt+I').trim() || 'Ctrl+Alt+I';
  return {
    language: str('language', 'th').toLowerCase() === 'en' ? 'en' : 'th',
    theme: str('theme', 'light').toLowerCase() === 'dark' ? 'dark' : 'light',
    autostart: bool('autostart'),
    hotkey,
    reconnect_mode: str('reconnect_mode', 'huawei_wan'),
    zte_host: host,
    zte_user: str('zte_user'),
    zte_pass_set: bool('zte_pass_set'),
    router_fallback_url: str('router_fallback_url'),
    router_fallback_method: method,
    router_fallback_user: str('router_fallback_user'),
    router_fallback_pass_set: bool('router_fallback_pass_set'),
  };
}

export function parseIp(raw: Record<string, unknown>): IpState {
  const coloName =
    (typeof raw.colo_name === 'string' && raw.colo_name) ||
    (typeof raw.colo === 'string' && raw.colo) ||
    '';
  return {
    loaded: true,
    ok: raw.ok === true,
    ip: typeof raw.ip === 'string' ? raw.ip : '',
    colo: typeof raw.colo === 'string' ? raw.colo : '',
    colo_name: coloName,
    latency_ms: typeof raw.latency_ms === 'number' ? raw.latency_ms : 0,
    error: typeof raw.error === 'string' ? raw.error : '',
  };
}

export function parseWarp(raw: Record<string, unknown> | null): WarpState {
  if (!raw) {
    return { checking: false, installed: false, connected: false, mode: 'warp', error: '' };
  }
  return {
    checking: false,
    installed: raw.installed === true,
    connected: raw.connected === true,
    mode: typeof raw.mode === 'string' ? raw.mode : 'warp',
    error: typeof raw.error === 'string' ? raw.error : '',
  };
}
