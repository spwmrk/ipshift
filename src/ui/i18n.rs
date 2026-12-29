//! Bilingual TH/EN strings with natural phrase spacing for Thai wrapping.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    Th,
    En,
}

impl Lang {
    pub const fn from_setting(value: &str) -> Self {
        if value.eq_ignore_ascii_case("en") { Self::En } else { Self::Th }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Th => "th",
            Self::En => "en",
        }
    }
}

pub fn tr(lang: Lang, key: &str) -> &'static str {
    match lang {
        Lang::Th => tr_th(key),
        Lang::En => tr_en(key),
    }
}

fn tr_th(key: &str) -> &'static str {
    match key {
        "state_ready" => "พร้อมเปลี่ยน IP",
        "state_busy" => "กำลังเปลี่ยน IP…",
        "state_done" => "เปลี่ยน IP สำเร็จ",
        "state_same" => "IP ยังเป็นตัวเดิม",
        "state_error" => "เปลี่ยน IP ไม่สำเร็จ",
        "tap_to_change" => "แตะเพื่อเปลี่ยน IP บ้าน",
        "tap_again" => "แตะเพื่อเปลี่ยน IP อีกครั้ง",
        "action_change_ip" => "เปลี่ยน IP บ้าน",
        "action_change_again" => "เปลี่ยน IP อีกครั้ง",
        "please_wait" => "กำลังดำเนินการ",
        "hero_connecting" => "กำลังเชื่อมต่อ",
        "hero_reconnecting" => "ตัดต่อ WAN",
        "hero_waiting_ip" => "รอ IP ใหม่",
        "shortcut_prefix" => "ปุ่มลัด",
        "current_ip_label" => "IP ปัจจุบัน",
        "warp_checking" => "กำลังตรวจสอบ...",
        "warp_not_found" => "ยังไม่ติดตั้ง warp-cli",
        "warp_connected" => "เชื่อมต่อแล้ว",
        "warp_disconnected" => "ปิดอยู่ (พร้อมใช้)",
        "download_warp" => "ดาวน์โหลด",
        "history_title" => "ประวัติ IP",
        "view_all" => "ดูทั้งหมด",
        "clear_history" => "ล้างประวัติ",
        "history_empty" => "ยังไม่มีประวัติการเปลี่ยน IP",
        "history_empty_hint" => "กดปุ่มด้านบนเพื่อเปลี่ยน IP และเริ่มบันทึก",
        "badge_same" => "เดิม",
        "settings_title" => "ตั้งค่า",
        "lang_label" => "ภาษา / Language",
        "theme_label" => "ธีม / Theme",
        "theme_light" => "สว่าง (Light)",
        "theme_dark" => "มืด (Dark)",
        "autostart_label" => "เปิดพร้อม Windows",
        "hotkey_label" => "ปุ่มลัด (Global Hotkey)",
        "record_key" => "กดปุ่มใหม่",
        "recording_key" => "รอรับปุ่ม...",
        "reconnect_mode_label" => "โหมดเปลี่ยน IP เราเตอร์",
        "mode_zte_wan" => "ZTE WAN Reconnect (แนะนำ)",
        "mode_zte_reboot" => "ZTE Router Reboot (สำรอง)",
        "mode_huawei_wan" => "Huawei HG8045X6 Reconnect (แนะนำ)",
        "mode_huawei_reboot" => "Huawei HG8045X6 Reboot (สำรอง)",
        "mode_upnp" => "UPnP-IGD (เราเตอร์ทั่วไป)",
        "mode_dhcp" => "DHCP Renew (ipconfig)",
        "mode_http" => "Custom Router HTTP URL",
        "zte_cred_label" => "บัญชีเราเตอร์ (Windows DPAPI)",
        "zte_hint" => "บันทึกรหัสผ่าน เข้ารหัสด้วย Windows DPAPI ในเครื่องเท่านั้น",
        "zte_pass_saved" => "บันทึกรหัสผ่านแล้ว (DPAPI) — เว้นว่างหากไม่เปลี่ยน",
        "clear_saved_pass" => "ลบรหัสที่บันทึก",
        "will_clear_pass" => "จะลบรหัสผ่านเมื่อกดบันทึก (กดอีกครั้งเพื่อยกเลิก)",
        "router_fallback_label" => "ตัวเลือกเสริม: Custom Router HTTP URL",
        "scan_upnp" => "สแกน UPnP",
        "scanning_upnp" => "กำลังสแกนเราเตอร์ UPnP...",
        "save" => "บันทึก",
        "saving" => "กำลังบันทึก…",
        "close" => "ปิด",
        "cancel" => "ยกเลิก",
        "saved" => "บันทึกการตั้งค่า เรียบร้อยแล้ว",
        "cleared" => "ล้างประวัติ IP เรียบร้อยแล้ว",
        "refreshed_msg" => "อัปเดตสถานะ Public IP ล่าสุดแล้ว",
        "confirm_clear_title" => "ยืนยันการล้างประวัติ",
        "confirm_clear" => "ต้องการล้างประวัติ IP ทั้งหมด หรือไม่?",
        "zte_login_title" => "ยืนยัน Validate Code",
        "zte_login_desc" => {
            "กรอก Validate Code จากรูปด้านล่าง ระบบจะคง Session ไว้ให้กดเปลี่ยน IP ได้ทันที (โหมด Reboot ต้องกรอกใหม่หลังรีบูตทุกครั้ง)"
        }
        "auto_blocked_hint" => "หยุดล็อกอินอัตโนมัติไว้ เพราะรหัสครั้งก่อนไม่ผ่าน กรุณาตรวจสอบบัญชีหรือกรอก Validate Code ด้านล่าง",
        "refresh_captcha" => "รีเฟรชรูป",
        "captcha_loading" => "กำลังโหลดรูป...",
        "captcha_label" => "Validate Code",
        "captcha_placeholder" => "พิมพ์ตัวอักษรจากรูป",
        "captcha_empty_err" => "กรุณากรอก Validate Code ให้ครบถ้วน",
        "zte_cred_missing_err" => "ยังไม่ได้ตั้งค่าบัญชีเราเตอร์ — กรุณากด 'บัญชีเราเตอร์' เพื่อกรอก Username/Password ก่อน",
        "edit_router_cred" => "บัญชีเราเตอร์",
        "confirm_login" => "ยืนยัน",
        "auto_login_busy" => "กำลังล็อกอิน…",
        "zte_sess_on" => "เราเตอร์พร้อมใช้",
        "zte_sess_off" => "ยืนยันรหัสเราเตอร์",
        "zte_login_ok" => "ล็อกอินเราเตอร์สำเร็จ!",
        "logout_router" => "ออกจากระบบเราเตอร์",
        "logged_out_router" => "ออกจาก Session เราเตอร์แล้ว",
        "tip_settings" => "ตั้งค่า / Settings",
        "tip_theme" => "สลับธีม / Toggle Theme",
        "tip_copy_ip" => "คัดลอก IP",
        "tip_refresh_ip" => "รีเฟรช IP",
        "offline" => "Offline",
        _ => "",
    }
}

fn tr_en(key: &str) -> &'static str {
    match key {
        "state_ready" => "Ready to Change IP",
        "state_busy" => "Changing IP…",
        "state_done" => "IP Changed",
        "state_same" => "IP Did Not Change",
        "state_error" => "Change IP Failed",
        "tap_to_change" => "Tap to change home IP",
        "tap_again" => "Tap to change IP again",
        "action_change_ip" => "Change Home IP",
        "action_change_again" => "Change IP Again",
        "please_wait" => "Working...",
        "hero_connecting" => "Connecting",
        "hero_reconnecting" => "Reconnecting",
        "hero_waiting_ip" => "Waiting IP",
        "shortcut_prefix" => "Shortcut",
        "current_ip_label" => "Current IP",
        "warp_checking" => "Checking...",
        "warp_not_found" => "warp-cli not installed",
        "warp_connected" => "Connected",
        "warp_disconnected" => "Disconnected",
        "download_warp" => "Download",
        "history_title" => "IP History",
        "view_all" => "View all",
        "clear_history" => "Clear",
        "history_empty" => "No IP change history yet",
        "history_empty_hint" => "Tap the button above to shift IP and record history",
        "badge_same" => "Same",
        "settings_title" => "Settings",
        "lang_label" => "Language",
        "theme_label" => "Theme",
        "theme_light" => "Light",
        "theme_dark" => "Dark",
        "autostart_label" => "Start with Windows",
        "hotkey_label" => "Global Hotkey",
        "record_key" => "Record Key",
        "recording_key" => "Press keys...",
        "reconnect_mode_label" => "Router Reconnect Mode",
        "mode_zte_wan" => "ZTE WAN Reconnect (Recommended)",
        "mode_zte_reboot" => "ZTE Router Reboot (Fallback)",
        "mode_huawei_wan" => "Huawei HG8045X6 Reconnect (Recommended)",
        "mode_huawei_reboot" => "Huawei HG8045X6 Reboot (Fallback)",
        "mode_upnp" => "UPnP-IGD (Standard Routers)",
        "mode_dhcp" => "DHCP Renew (ipconfig)",
        "mode_http" => "Custom Router HTTP URL",
        "zte_cred_label" => "Router Account (Windows DPAPI)",
        "zte_hint" => "Password is encrypted locally with Windows DPAPI.",
        "zte_pass_saved" => "Password saved (DPAPI) — leave blank to keep",
        "clear_saved_pass" => "Clear saved",
        "will_clear_pass" => "Password will be cleared on Save (click to undo)",
        "router_fallback_label" => "Optional: Custom Router HTTP URL",
        "scan_upnp" => "Scan UPnP",
        "scanning_upnp" => "Scanning UPnP routers...",
        "save" => "Save",
        "saving" => "Saving…",
        "close" => "Close",
        "cancel" => "Cancel",
        "saved" => "Settings saved",
        "cleared" => "IP history cleared",
        "refreshed_msg" => "Public IP refreshed",
        "confirm_clear_title" => "Clear History",
        "confirm_clear" => "Clear all IP history records?",
        "zte_login_title" => "Router Validate Code",
        "zte_login_desc" => {
            "Enter the Validate Code. Your session stays alive for 1-click IP changes (Reboot modes need a new code after each reboot)."
        }
        "auto_blocked_hint" => {
            "Auto-login is paused after a previous failed login. Check credentials or enter the Validate Code below."
        }
        "refresh_captcha" => "Refresh",
        "captcha_loading" => "Loading image...",
        "captcha_label" => "Validate Code",
        "captcha_placeholder" => "Enter characters from image",
        "captcha_empty_err" => "Please enter the Validate Code.",
        "zte_cred_missing_err" => {
            "Router credentials not set — click 'Router Login' to enter Username & Password first."
        }
        "edit_router_cred" => "Router Login",
        "confirm_login" => "Confirm",
        "auto_login_busy" => "Logging in…",
        "zte_sess_on" => "Router Ready",
        "zte_sess_off" => "Router Verify",
        "zte_login_ok" => "Logged into router!",
        "logout_router" => "Logout router",
        "logged_out_router" => "Logged out of router session",
        "tip_settings" => "Settings",
        "tip_theme" => "Toggle Theme",
        "tip_copy_ip" => "Copy IP",
        "tip_refresh_ip" => "Refresh IP",
        "offline" => "Offline",
        _ => "",
    }
}

pub fn copied_msg(lang: Lang, ip: &str) -> String {
    match lang {
        Lang::Th => format!("คัดลอก IP {ip} แล้ว"),
        Lang::En => format!("Copied IP {ip}"),
    }
}

pub fn view_all_label(lang: Lang, count: usize) -> String {
    format!("{} ({count})", tr(lang, "view_all"))
}

pub fn upnp_found_msg(lang: Lang, name: &str) -> String {
    match lang {
        Lang::Th => format!("สแกน UPnP: พบเราเตอร์ {name}"),
        Lang::En => format!("UPnP scan: found {name}"),
    }
}

pub fn upnp_not_found_msg(lang: Lang, gateway: &str) -> String {
    match lang {
        Lang::Th => format!("สแกน UPnP: ไม่พบเราเตอร์ ({gateway})"),
        Lang::En => format!("UPnP scan: no router found ({gateway})"),
    }
}

pub const ROUTER_MODES: [(&str, &str); 7] = [
    ("zte_wan", "mode_zte_wan"),
    ("zte_reboot", "mode_zte_reboot"),
    ("huawei_wan", "mode_huawei_wan"),
    ("huawei_reboot", "mode_huawei_reboot"),
    ("upnp", "mode_upnp"),
    ("dhcp", "mode_dhcp"),
    ("http", "mode_http"),
];

pub fn mode_label(lang: Lang, value: &str) -> &'static str {
    ROUTER_MODES.iter().find(|(id, _)| *id == value).map_or("Huawei HG8045X6 Reconnect", |(_, key)| tr(lang, key))
}

pub fn is_router_session_mode(mode: &str) -> bool {
    matches!(mode, "zte_wan" | "zte_reboot" | "huawei_wan" | "huawei_reboot")
}

/// Short human-friendly chip label for the Home status pill.
pub fn mode_short_label(mode: &str) -> &'static str {
    match mode {
        "huawei_wan" => "Huawei HG8045X6 · WAN",
        "huawei_reboot" => "Huawei HG8045X6 · Reboot",
        "zte_wan" => "ZTE F6107A · WAN",
        "zte_reboot" => "ZTE F6107A · Reboot",
        "upnp" => "UPnP-IGD",
        "dhcp" => "DHCP Renew",
        "http" => "Custom HTTP",
        _ => "Huawei HG8045X6 · WAN",
    }
}
