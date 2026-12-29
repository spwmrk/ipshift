#![windows_subsystem = "windows"]

mod ui;

use std::sync::{Arc, mpsc};

use changeip::app::{App, Env};
use changeip::{crc32, data_dir, log, win};
use eframe::egui::{IconData, ViewportBuilder};

use crate::ui::bridge::{RepaintHandle, UiBridge, UiEvent};
use crate::ui::{IpShiftApp, theme};

const TITLE: &str = "IPShift";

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

    let (event_tx, event_rx) = mpsc::channel::<UiEvent>();
    let repaint = RepaintHandle::default();
    let emit_tx = event_tx.clone();
    let emit_repaint = repaint.clone();

    let app = App::start(Env::with_events(dir, move |event| {
        let _ = emit_tx.send(UiEvent::App(event));
        emit_repaint.wake();
    }))?;

    let mut viewport = ViewportBuilder::default()
        .with_title(TITLE)
        .with_inner_size([420.0, 680.0])
        .with_min_inner_size([420.0, 680.0])
        .with_max_inner_size([420.0, 680.0])
        .with_resizable(false)
        .with_maximize_button(false);
    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    #[cfg(feature = "wgpu-backend")]
    let renderer = eframe::Renderer::Wgpu;
    #[cfg(not(feature = "wgpu-backend"))]
    let renderer = eframe::Renderer::Glow;

    let options = eframe::NativeOptions { viewport, renderer, multisampling: 4, ..Default::default() };

    let bridge_app = app.clone();
    eframe::run_native(
        TITLE,
        options,
        Box::new(move |cc| {
            if let Err(err) = theme::install_fonts(&cc.egui_ctx) {
                log!("fonts: {err}");
            }
            repaint.set_context(cc.egui_ctx.clone());
            let bridge = UiBridge::spawn(bridge_app, event_tx, event_rx, repaint);
            Ok(Box::new(IpShiftApp::new(&cc.egui_ctx, app, bridge)))
        }),
    )
    .map_err(|e| format!("เปิดหน้าต่างโปรแกรมไม่สำเร็จ\n\n{e}"))
}

fn load_app_icon() -> Option<IconData> {
    let img = image::load_from_memory(include_bytes!("../assets/icon.ico")).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(IconData { rgba: img.into_raw(), width, height })
}
