#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::Duration;

use changeip::app::{App, Env};
use changeip::{crc32, data_dir, log, warp, win};
use serde_json::{Map, Value, json};
use tauri::window::{Effect, EffectsBuilder};
use tauri::{AppHandle, Emitter, Manager, State, Theme, WebviewWindow, WindowEvent};

const TITLE: &str = "IPShift";

struct Host {
    app: Arc<App>,
    closing: AtomicBool,
}

fn apply_window_surface(window: &WebviewWindow, dark: bool) {
    let theme = if dark { Theme::Dark } else { Theme::Light };
    let _ = window.set_theme(Some(theme));
    let effect = if dark { Effect::MicaDark } else { Effect::MicaLight };
    if window.set_effects(EffectsBuilder::new().effect(effect).build()).is_err() {
        let _ = window.set_effects(EffectsBuilder::new().effect(Effect::Acrylic).build());
    }
}

#[tauri::command]
fn get_snapshot(host: State<'_, Host>) -> Value {
    let snap = host.app.quick_snapshot();
    json!({
        "router": snap.router.to_json(),
        "default_gateway": snap.default_gateway,
        "settings": snap.settings,
        "hotkey_error": snap.hotkey_error,
        "history": snap.history.into_iter().map(|r| r.to_json()).collect::<Vec<_>>(),
        "changing": snap.changing,
        "version": env!("CARGO_PKG_VERSION"),
    })
}

#[tauri::command]
async fn check_ip(host: State<'_, Host>) -> Result<Value, String> {
    let app = host.app.clone();
    tauri::async_runtime::spawn_blocking(move || app.check_ip()).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn warp_status(host: State<'_, Host>) -> Result<Value, String> {
    let app = host.app.clone();
    tauri::async_runtime::spawn_blocking(move || app.publish_warp(warp::status())).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn warp_toggle(host: State<'_, Host>, enable: bool) -> Result<Value, String> {
    let app = host.app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let warp = app.publish_warp(warp::set_connected(enable));
        thread::sleep(Duration::from_millis(1500));
        let ip = app.check_ip();
        json!({ "warp": warp, "ip": ip })
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn warp_set_mode(host: State<'_, Host>, mode: String) -> Result<Value, String> {
    let app = host.app.clone();
    tauri::async_runtime::spawn_blocking(move || app.publish_warp(warp::set_mode(&mode)))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn warp_install(host: State<'_, Host>, app_handle: AppHandle) -> Result<Value, String> {
    let app = host.app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let res = warp::install_with_progress(|phase| {
            let _ = app_handle.emit("warp_install_phase", phase);
        });
        if let Some(warp_state) = res.get("warp").cloned() {
            app.publish_warp(warp_state);
        }
        res
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn change_ip(host: State<'_, Host>, method: String) -> Value {
    host.app.change_ip(&method)
}

#[tauri::command]
async fn get_captcha(host: State<'_, Host>) -> Result<Value, String> {
    let app = host.app.clone();
    tauri::async_runtime::spawn_blocking(move || app.captcha()).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn router_login(host: State<'_, Host>, code: String) -> Result<Value, String> {
    let app = host.app.clone();
    tauri::async_runtime::spawn_blocking(move || app.login(&code)).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn router_auto_login(host: State<'_, Host>) -> Result<Value, String> {
    let app = host.app.clone();
    tauri::async_runtime::spawn_blocking(move || app.auto_login()).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn router_logout(host: State<'_, Host>) -> Result<Value, String> {
    let app = host.app.clone();
    tauri::async_runtime::spawn_blocking(move || app.logout()).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn update_settings(host: State<'_, Host>, updates: Map<String, Value>) -> Result<Value, String> {
    let app = host.app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut res = app.update_settings(&updates);
        res["router"] = app.router_status();
        res
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn scan_upnp(host: State<'_, Host>) -> Result<Value, String> {
    let app = host.app.clone();
    tauri::async_runtime::spawn_blocking(move || app.scan_upnp()).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn clear_history(host: State<'_, Host>) -> Result<Value, String> {
    let app = host.app.clone();
    tauri::async_runtime::spawn_blocking(move || json!({ "ok": true, "deleted": app.storage.clear_history() }))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn open_url(url: String) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || win::open_url(&url)).await.map_err(|e| e.to_string())
}

#[tauri::command]
fn set_window_theme(window: WebviewWindow, theme: String) {
    apply_window_surface(&window, theme.eq_ignore_ascii_case("dark"));
}

#[tauri::command]
fn show_window(window: WebviewWindow) {
    let _ = window.show();
    let _ = window.set_focus();
}

fn main() {
    if let Err(err) = run() {
        log!("fatal: {err}");
        win::error_box(TITLE, &err);
    }
}

fn run() -> Result<(), String> {
    let dir = data_dir();
    let id = crc32(0, dir.to_string_lossy().to_lowercase().as_bytes());
    if !win::claim_single_instance(&format!("Local\\CleanChangeIP-{id:08x}")) {
        win::focus_window(TITLE);
        return Ok(());
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    log::init(&dir);

    let handle_slot: Arc<OnceLock<AppHandle>> = Arc::new(OnceLock::new());
    let emit_slot = handle_slot.clone();

    let app = App::start(Env::with_events(dir, move |event| {
        if let Some(handle) = emit_slot.get() {
            let (name, payload) = event.to_legacy();
            let _ = handle.emit(name, payload);
        }
    }))?;

    let initial_dark = app.storage.settings().get("theme").eq_ignore_ascii_case("dark");
    let state = Host { app, closing: AtomicBool::new(false) };

    tauri::Builder::default()
        .manage(state)
        .setup(move |tauri_app| {
            let _ = handle_slot.set(tauri_app.handle().clone());
            if let Some(window) = tauri_app.get_webview_window("main") {
                apply_window_surface(&window, initial_dark);
                // Safety fallback if the webview takes unexpectedly long to call show_window.
                let fallback = window.clone();
                thread::spawn(move || {
                    thread::sleep(Duration::from_millis(1200));
                    if !fallback.is_visible().unwrap_or(true) {
                        let _ = fallback.show();
                    }
                });
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let host = window.state::<Host>();
                if !host.closing.swap(true, Ordering::SeqCst) {
                    api.prevent_close();
                    let _ = window.hide();
                    let app = host.app.clone();
                    let handle = window.app_handle().clone();
                    thread::Builder::new()
                        .name("app-shutdown".into())
                        .spawn(move || {
                            app.shutdown();
                            handle.exit(0);
                        })
                        .expect("spawn shutdown thread");
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            check_ip,
            warp_status,
            warp_toggle,
            warp_set_mode,
            warp_install,
            change_ip,
            get_captcha,
            router_login,
            router_auto_login,
            router_logout,
            update_settings,
            scan_upnp,
            clear_history,
            open_url,
            set_window_theme,
            show_window,
        ])
        .run(tauri::generate_context!())
        .map_err(|e| format!("เปิดหน้าต่างโปรแกรมไม่สำเร็จ\n\n{e}"))
}
