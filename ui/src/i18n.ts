import type { Lang } from './types';

const TH = {
  state_ready: 'พร้อมเปลี่ยน IP',
  state_busy: 'กำลังเปลี่ยน IP…',
  state_done: 'เปลี่ยน IP สำเร็จ',
  state_same: 'IP ยังเป็นตัวเดิม',
  state_error: 'เปลี่ยน IP ไม่สำเร็จ',
  action_change_ip: 'เปลี่ยน IP บ้าน',
  action_change_again: 'เปลี่ยน IP อีกครั้ง',
  hero_connecting: 'กำลังเชื่อมต่อ…',
  hero_reconnecting: 'กำลังตัดต่อ WAN…',
  hero_waiting_ip: 'กำลังรอ IP ใหม่…',
  current_ip_label: 'Public IP ปัจจุบัน',
  warp_checking: 'กำลังตรวจสอบ…',
  warp_not_found: 'ยังไม่ติดตั้ง Cloudflare WARP',
  warp_connected: 'เชื่อมต่อแล้ว',
  warp_disconnected: 'ปิดอยู่ · พร้อมใช้งาน',
  install_warp: 'ติดตั้ง',
  installing_warp: 'กำลังติดตั้ง…',
  warp_phase_downloading: 'กำลังดาวน์โหลดตัวติดตั้ง…',
  warp_phase_installing: 'กำลังติดตั้ง (ยืนยัน UAC)…',
  warp_phase_initializing: 'กำลังเริ่มบริการ WARP…',
  warp_installed_ok: 'ติดตั้ง Cloudflare WARP สำเร็จ',
  warp_installed_reboot: 'ติดตั้ง WARP สำเร็จ (แนะนำให้รีสตาร์ทเครื่อง)',
  warp_install_cancelled: 'ยกเลิกการติดตั้ง WARP',
  warp_install_failed: 'ติดตั้ง Cloudflare WARP ไม่สำเร็จ',
  tip_warp_website: 'เปิดหน้าเว็บดาวน์โหลด',
  history_title: 'ประวัติ IP',
  view_all: 'ทั้งหมด',
  clear_history: 'ล้าง',
  history_empty: 'ยังไม่มีประวัติการเปลี่ยน IP',
  history_empty_hint: 'กดปุ่มด้านบนหรือใช้ปุ่มลัดเพื่อเริ่มเปลี่ยน IP',
  settings_title: 'ตั้งค่า',
  sec_general: 'ทั่วไป',
  sec_connection: 'การเชื่อมต่อและปุ่มลัด',
  lang_label: 'ภาษา',
  theme_label: 'ธีม',
  theme_light: 'สว่าง',
  theme_dark: 'มืด',
  autostart_label: 'เปิดพร้อม Windows',
  hotkey_label: 'ปุ่มลัด',
  record_key: 'เปลี่ยนปุ่ม',
  recording_key: 'กดปุ่ม…',
  reconnect_mode_label: 'โหมดเปลี่ยน IP',
  mode_zte_wan: 'ZTE WAN Reconnect (แนะนำ)',
  mode_zte_reboot: 'ZTE Router Reboot (สำรอง)',
  mode_huawei_wan: 'Huawei HG8045X6 Reconnect (แนะนำ)',
  mode_huawei_reboot: 'Huawei HG8045X6 Reboot (สำรอง)',
  mode_upnp: 'UPnP-IGD (เราเตอร์ทั่วไป)',
  mode_dhcp: 'DHCP Renew (ipconfig)',
  mode_http: 'Custom Router HTTP URL',
  zte_cred_label: 'บัญชีเราเตอร์',
  zte_hint: 'รหัสผ่านเข้ารหัสด้วย Windows DPAPI เก็บในเครื่องเท่านั้น',
  zte_pass_saved: 'บันทึกรหัสผ่านแล้ว (DPAPI) — เว้นว่างหากไม่เปลี่ยน',
  clear_saved_pass: 'ลบรหัสที่บันทึก',
  will_clear_pass: 'จะลบรหัสผ่านเมื่อกดบันทึก (กดอีกครั้งเพื่อยกเลิก)',
  router_fallback_label: 'Custom HTTP URL (ตัวเลือกเสริม)',
  scan_upnp: 'สแกน UPnP',
  scanning_upnp: 'กำลังสแกนเราเตอร์ UPnP…',
  save: 'บันทึก',
  saving: 'กำลังบันทึก…',
  close: 'ปิด',
  cancel: 'ยกเลิก',
  saved: 'บันทึกการตั้งค่าแล้ว',
  cleared: 'ล้างประวัติ IP แล้ว',
  refreshed_msg: 'อัปเดต Public IP ล่าสุดแล้ว',
  confirm_clear_title: 'ล้างประวัติทั้งหมด',
  confirm_clear: 'ต้องการล้างประวัติ IP ทั้งหมดหรือไม่?',
  zte_login_title: 'ยืนยัน Validate Code',
  zte_login_desc: 'กรอก Validate Code จากรูปด้านล่าง ระบบจะคง Session ไว้ให้กดเปลี่ยน IP ได้ทันที',
  auto_blocked_hint: 'หยุดล็อกอินอัตโนมัติไว้ เพราะรหัสครั้งก่อนไม่ผ่าน กรุณาตรวจสอบบัญชีหรือกรอก Validate Code ด้านล่าง',
  refresh_captcha: 'รีเฟรช',
  captcha_loading: 'กำลังโหลดรูป…',
  captcha_label: 'Validate Code',
  captcha_placeholder: 'พิมพ์ตัวอักษรจากรูป',
  captcha_empty_err: 'กรุณากรอก Validate Code ให้ครบถ้วน',
  zte_cred_missing_err: 'ยังไม่ได้ตั้งค่าบัญชีเราเตอร์ — กด "บัญชีเราเตอร์" เพื่อกรอกก่อน',
  edit_router_cred: 'บัญชีเราเตอร์',
  confirm_login: 'ยืนยัน',
  auto_login_busy: 'กำลังล็อกอิน…',
  zte_sess_on: 'เราเตอร์พร้อมใช้',
  zte_sess_off: 'ยืนยันรหัสเราเตอร์',
  zte_login_ok: 'ล็อกอินเราเตอร์สำเร็จ',
  logout_router: 'ออกจากระบบเราเตอร์',
  logged_out_router: 'ออกจาก Session เราเตอร์แล้ว',
  tip_settings: 'ตั้งค่า',
  tip_theme: 'สลับธีม',
  tip_copy_ip: 'คัดลอก IP',
  tip_refresh_ip: 'รีเฟรช IP',
  offline: 'Offline',
  host_label: 'ที่อยู่เราเตอร์ (Host)',
  user_label: 'ชื่อผู้ใช้',
  pass_label: 'รหัสผ่าน',
  host_placeholder: '192.168.1.1',
  same_ip_tip: 'ISP ยังจ่าย IP เดิม',
  hotkey_need_mod: 'ต้องมี Ctrl, Alt หรือ Shift ร่วมด้วย (ยกเว้น F1–F12)',
  err_fetch_captcha: 'ไม่สามารถดึงรูป Validate Code ได้',
  err_start_change: 'เริ่มเปลี่ยน IP ไม่สำเร็จ',
  err_login_failed: 'ล็อกอินไม่สำเร็จ กรุณาตรวจสอบ Validate Code',
} as const;

export type TrKey = keyof typeof TH;

const EN: Record<TrKey, string> = {
  state_ready: 'Ready to Shift IP',
  state_busy: 'Shifting IP…',
  state_done: 'IP Shifted',
  state_same: 'Same IP Returned',
  state_error: 'Shift Failed',
  action_change_ip: 'Shift Home IP',
  action_change_again: 'Shift IP Again',
  hero_connecting: 'Connecting…',
  hero_reconnecting: 'Reconnecting WAN…',
  hero_waiting_ip: 'Waiting for new IP…',
  current_ip_label: 'Current Public IP',
  warp_checking: 'Checking…',
  warp_not_found: 'Cloudflare WARP not installed',
  warp_connected: 'Connected',
  warp_disconnected: 'Off · Ready',
  install_warp: 'Install',
  installing_warp: 'Installing…',
  warp_phase_downloading: 'Downloading installer…',
  warp_phase_installing: 'Installing (approve UAC)…',
  warp_phase_initializing: 'Starting WARP service…',
  warp_installed_ok: 'Cloudflare WARP installed',
  warp_installed_reboot: 'WARP installed (restart recommended)',
  warp_install_cancelled: 'WARP installation cancelled',
  warp_install_failed: 'Failed to install Cloudflare WARP',
  tip_warp_website: 'Open download page',
  history_title: 'IP History',
  view_all: 'All',
  clear_history: 'Clear',
  history_empty: 'No IP history yet',
  history_empty_hint: 'Shift your IP above or use the hotkey to start recording',
  settings_title: 'Settings',
  sec_general: 'General',
  sec_connection: 'Connection & Shortcut',
  lang_label: 'Language',
  theme_label: 'Theme',
  theme_light: 'Light',
  theme_dark: 'Dark',
  autostart_label: 'Start with Windows',
  hotkey_label: 'Global Hotkey',
  record_key: 'Record',
  recording_key: 'Press keys…',
  reconnect_mode_label: 'Reconnect Mode',
  mode_zte_wan: 'ZTE WAN Reconnect (Recommended)',
  mode_zte_reboot: 'ZTE Router Reboot (Fallback)',
  mode_huawei_wan: 'Huawei HG8045X6 Reconnect (Recommended)',
  mode_huawei_reboot: 'Huawei HG8045X6 Reboot (Fallback)',
  mode_upnp: 'UPnP-IGD (Standard Routers)',
  mode_dhcp: 'DHCP Renew (ipconfig)',
  mode_http: 'Custom Router HTTP URL',
  zte_cred_label: 'Router Account',
  zte_hint: 'Password is encrypted locally with Windows DPAPI',
  zte_pass_saved: 'Password saved (DPAPI) — leave blank to keep',
  clear_saved_pass: 'Clear saved',
  will_clear_pass: 'Password will be cleared on Save (click to undo)',
  router_fallback_label: 'Custom HTTP URL (Optional)',
  scan_upnp: 'Scan UPnP',
  scanning_upnp: 'Scanning UPnP routers…',
  save: 'Save',
  saving: 'Saving…',
  close: 'Close',
  cancel: 'Cancel',
  saved: 'Settings saved',
  cleared: 'IP history cleared',
  refreshed_msg: 'Public IP refreshed',
  confirm_clear_title: 'Clear History',
  confirm_clear: 'Clear all IP history records?',
  zte_login_title: 'Router Validate Code',
  zte_login_desc: 'Enter the Validate Code below. Your session stays active for one-click IP shifts.',
  auto_blocked_hint:
    'Auto-login is paused after a previous failed login. Check credentials or enter the Validate Code below.',
  refresh_captcha: 'Refresh',
  captcha_loading: 'Loading…',
  captcha_label: 'Validate Code',
  captcha_placeholder: 'Enter characters from image',
  captcha_empty_err: 'Please enter the Validate Code',
  zte_cred_missing_err: 'Router credentials not set — open Router Account first',
  edit_router_cred: 'Router Account',
  confirm_login: 'Confirm',
  auto_login_busy: 'Logging in…',
  zte_sess_on: 'Router Ready',
  zte_sess_off: 'Verify Router',
  zte_login_ok: 'Logged into router',
  logout_router: 'Logout router',
  logged_out_router: 'Logged out of router session',
  tip_settings: 'Settings',
  tip_theme: 'Toggle Theme',
  tip_copy_ip: 'Copy IP',
  tip_refresh_ip: 'Refresh IP',
  offline: 'Offline',
  host_label: 'Router Address (Host)',
  user_label: 'Username',
  pass_label: 'Password',
  host_placeholder: '192.168.1.1',
  same_ip_tip: 'ISP returned the same IP',
  hotkey_need_mod: 'Include Ctrl, Alt, or Shift (except F1–F12)',
  err_fetch_captcha: 'Failed to load Validate Code image',
  err_start_change: 'Failed to start IP shift',
  err_login_failed: 'Login failed — check Validate Code or credentials',
};

export function tr(lang: Lang, key: TrKey): string {
  return lang === 'en' ? EN[key] : TH[key];
}

export function copiedMsg(lang: Lang, ip: string): string {
  return lang === 'en' ? `Copied ${ip}` : `คัดลอก IP ${ip} แล้ว`;
}

export function upnpFoundMsg(lang: Lang, name: string): string {
  return lang === 'en' ? `UPnP scan: found ${name}` : `สแกน UPnP: พบเราเตอร์ ${name}`;
}

export function upnpNotFoundMsg(lang: Lang, gateway: string): string {
  return lang === 'en' ? `UPnP scan: no router found (${gateway})` : `สแกน UPnP: ไม่พบเราเตอร์ (${gateway})`;
}

export const ROUTER_MODES: ReadonlyArray<{ id: string; key: TrKey }> = [
  { id: 'huawei_wan', key: 'mode_huawei_wan' },
  { id: 'huawei_reboot', key: 'mode_huawei_reboot' },
  { id: 'zte_wan', key: 'mode_zte_wan' },
  { id: 'zte_reboot', key: 'mode_zte_reboot' },
  { id: 'upnp', key: 'mode_upnp' },
  { id: 'dhcp', key: 'mode_dhcp' },
  { id: 'http', key: 'mode_http' },
];

export function isRouterSessionMode(mode: string): boolean {
  return mode === 'huawei_wan' || mode === 'huawei_reboot' || mode === 'zte_wan' || mode === 'zte_reboot';
}

export function modeShortLabel(mode: string): string {
  switch (mode) {
    case 'huawei_wan':
      return 'Huawei HG8045X6 · WAN';
    case 'huawei_reboot':
      return 'Huawei HG8045X6 · Reboot';
    case 'zte_wan':
      return 'ZTE F6107A · WAN';
    case 'zte_reboot':
      return 'ZTE F6107A · Reboot';
    case 'upnp':
      return 'UPnP-IGD';
    case 'dhcp':
      return 'DHCP Renew';
    case 'http':
      return 'Custom HTTP';
    default:
      return 'Huawei HG8045X6 · WAN';
  }
}
