//! Light and dark visual tokens plus offline Windows font loading (Thai + Latin + Mono).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow, Stroke, Visuals,
    style::ScrollStyle,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeMode {
    #[default]
    Light,
    Dark,
}

impl ThemeMode {
    pub const fn from_setting(value: &str) -> Self {
        if value.eq_ignore_ascii_case("dark") { Self::Dark } else { Self::Light }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub const fn toggle(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::Light,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageTint {
    Idle,
    Busy,
    Done,
    Error,
}

/// `Graphite & Signal` palette tokens for Light and Dark modes.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub mode: ThemeMode,
    pub bg_app: Color32,
    pub bg_card: Color32,
    pub bg_subtle: Color32,
    pub bg_input: Color32,
    pub border: Color32,
    pub tint_done: Color32,
    pub tint_busy: Color32,
    pub tint_error: Color32,
    pub accent: Color32,
    pub accent_bright: Color32,
    pub primary_btn: Color32,
    pub primary_btn_hover: Color32,
    pub amber: Color32,
    pub amber_text: Color32,
    pub danger: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub switch_off: Color32,
    pub backdrop: Color32,
    pub shadow_card: Shadow,
    pub shadow_sheet: Shadow,
}

impl Palette {
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Light => Self {
                mode,
                bg_app: Color32::from_rgb(0xF2, 0xF4, 0xF7),
                bg_card: Color32::WHITE,
                bg_subtle: Color32::from_rgb(0xEA, 0xEC, 0xEF),
                bg_input: Color32::from_rgb(0xF7, 0xF8, 0xFA),
                border: Color32::from_rgb(0xD8, 0xDF, 0xE8),
                tint_done: Color32::from_rgb(0xDC, 0xFC, 0xE7),
                tint_busy: Color32::from_rgb(0xFF, 0xED, 0xD5),
                tint_error: Color32::from_rgb(0xFE, 0xE2, 0xE2),
                accent: Color32::from_rgb(0x15, 0x80, 0x3D),
                accent_bright: Color32::from_rgb(0x16, 0xA3, 0x4A),
                primary_btn: Color32::from_rgb(0x16, 0xA3, 0x4A),
                primary_btn_hover: Color32::from_rgb(0x15, 0x80, 0x3D),
                amber: Color32::from_rgb(0xEA, 0x58, 0x0C),
                amber_text: Color32::from_rgb(0xC2, 0x41, 0x0C),
                danger: Color32::from_rgb(0xDC, 0x26, 0x26),
                text_primary: Color32::from_rgb(0x0F, 0x17, 0x2A),
                text_secondary: Color32::from_rgb(0x33, 0x41, 0x55),
                text_muted: Color32::from_rgb(0x47, 0x55, 0x69),
                switch_off: Color32::from_rgb(0xCB, 0xD5, 0xE1),
                backdrop: Color32::from_rgba_unmultiplied(0x0F, 0x17, 0x2A, 130),
                shadow_card: Shadow {
                    offset: [0, 2],
                    blur: 10,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(0x0F, 0x17, 0x2A, 14),
                },
                shadow_sheet: Shadow {
                    offset: [0, -6],
                    blur: 24,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(0x0F, 0x17, 0x2A, 52),
                },
            },
            ThemeMode::Dark => Self {
                mode,
                bg_app: Color32::from_rgb(0x0D, 0x11, 0x17),
                bg_card: Color32::from_rgb(0x16, 0x1B, 0x22),
                bg_subtle: Color32::from_rgb(0x21, 0x26, 0x2D),
                bg_input: Color32::from_rgb(0x0A, 0x0E, 0x13),
                border: Color32::from_rgb(0x2C, 0x35, 0x40),
                tint_done: Color32::from_rgb(0x0E, 0x2F, 0x1E),
                tint_busy: Color32::from_rgb(0x33, 0x1F, 0x0E),
                tint_error: Color32::from_rgb(0x35, 0x14, 0x1A),
                accent: Color32::from_rgb(0x22, 0xC5, 0x5E),
                accent_bright: Color32::from_rgb(0x4A, 0xDE, 0x80),
                primary_btn: Color32::from_rgb(0x16, 0xA3, 0x4A),
                primary_btn_hover: Color32::from_rgb(0x15, 0x80, 0x3D),
                amber: Color32::from_rgb(0xF5, 0x9E, 0x0B),
                amber_text: Color32::from_rgb(0xFB, 0xBF, 0x24),
                danger: Color32::from_rgb(0xF8, 0x71, 0x71),
                text_primary: Color32::from_rgb(0xF1, 0xF5, 0xF9),
                text_secondary: Color32::from_rgb(0xCB, 0xD5, 0xE1),
                text_muted: Color32::from_rgb(0x94, 0xA3, 0xB8),
                switch_off: Color32::from_rgb(0x3D, 0x46, 0x52),
                backdrop: Color32::from_rgba_unmultiplied(0x02, 0x06, 0x17, 165),
                shadow_card: Shadow {
                    offset: [0, 3],
                    blur: 12,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, 82),
                },
                shadow_sheet: Shadow {
                    offset: [0, -6],
                    blur: 26,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, 140),
                },
            },
        }
    }

    pub const fn tint_color(self, tint: StageTint) -> Color32 {
        match tint {
            StageTint::Idle => self.bg_app,
            StageTint::Busy => self.tint_busy,
            StageTint::Done => self.tint_done,
            StageTint::Error => self.tint_error,
        }
    }

    pub fn with_alpha(color: Color32, alpha: u8) -> Color32 {
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
    }
}

pub fn semibold_family() -> FontFamily {
    FontFamily::Name(Arc::from("semibold"))
}

pub fn bold_family() -> FontFamily {
    FontFamily::Name(Arc::from("bold"))
}

pub fn mono_bold_family() -> FontFamily {
    FontFamily::Name(Arc::from("mono_bold"))
}

pub const fn font_regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn font_semibold(size: f32) -> FontId {
    FontId::new(size, semibold_family())
}

pub fn font_bold(size: f32) -> FontId {
    FontId::new(size, bold_family())
}

pub fn font_mono_bold(size: f32) -> FontId {
    FontId::new(size, mono_bold_family())
}

pub const CARD_RADIUS: CornerRadius = CornerRadius::same(14);
pub const ITEM_RADIUS: CornerRadius = CornerRadius::same(10);
pub const BTN_RADIUS: CornerRadius = CornerRadius::same(12);

pub fn card_frame(p: Palette, inner: Margin) -> egui::Frame {
    egui::Frame::new()
        .fill(p.bg_card)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CARD_RADIUS)
        .shadow(p.shadow_card)
        .inner_margin(inner)
}

pub fn input_frame(p: Palette, focused: bool, subtle: bool) -> egui::Frame {
    let fill = if subtle { p.bg_subtle } else { p.bg_input };
    let stroke = if focused { Stroke::new(1.5, p.accent_bright) } else { Stroke::new(1.0, p.border) };
    egui::Frame::new().fill(fill).stroke(stroke).corner_radius(ITEM_RADIUS).inner_margin(Margin::symmetric(10, 6))
}

/// Load Windows UI fonts offline with Thai complex-script support (`Leelawadee UI` / `Tahoma`).
///
/// Since `eframe`'s `default_fonts` feature is disabled, every family must contain at least one valid font.
pub fn install_fonts(ctx: &egui::Context) -> Result<(), String> {
    let fonts_dir = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"))
        .join("Fonts");

    let mut font_data: BTreeMap<String, Arc<FontData>> = BTreeMap::new();
    let mut try_load = |key: &str, file: &str| -> bool {
        let path: std::path::PathBuf = fonts_dir.join(file);
        load_font_file(&path)
            .map(|bytes| {
                font_data.insert(key.to_owned(), Arc::new(FontData::from_owned(bytes)));
            })
            .is_some()
    };

    let has_segoe = try_load("segoe", "segoeui.ttf");
    let has_segoe_sb = try_load("segoe_sb", "seguisb.ttf");
    let has_segoe_bold = try_load("segoe_bold", "segoeuib.ttf");
    let has_leelaw = try_load("leelaw", "LeelawUI.ttf");
    let has_leelaw_bold = try_load("leelaw_bold", "LeelaUIb.ttf");
    let has_tahoma = try_load("tahoma", "tahoma.ttf");
    let has_tahoma_bold = try_load("tahoma_bold", "tahomabd.ttf");
    let has_consola = try_load("consola", "consola.ttf");
    let has_consola_bold = try_load("consola_bold", "consolab.ttf");
    let has_symbol = try_load("segoe_sym", "seguisym.ttf");

    if font_data.is_empty() {
        return Err(format!("ไม่พบฟอนต์ระบบใน {}", fonts_dir.display()));
    }

    let push_if = |list: &mut Vec<String>, ok: bool, name: &str| {
        if ok && !list.iter().any(|existing| existing == name) {
            list.push(name.to_owned());
        }
    };

    let mut proportional = Vec::new();
    push_if(&mut proportional, has_segoe, "segoe");
    push_if(&mut proportional, has_leelaw, "leelaw");
    push_if(&mut proportional, has_tahoma, "tahoma");
    push_if(&mut proportional, has_symbol, "segoe_sym");
    if proportional.is_empty()
        && let Some(first) = font_data.keys().next()
    {
        proportional.push(first.clone());
    }

    let mut semibold = Vec::new();
    push_if(&mut semibold, has_segoe_sb, "segoe_sb");
    push_if(&mut semibold, has_segoe_bold, "segoe_bold");
    push_if(&mut semibold, has_leelaw, "leelaw");
    push_if(&mut semibold, has_tahoma, "tahoma");
    for fallback in &proportional {
        push_if(&mut semibold, true, fallback);
    }

    let mut bold = Vec::new();
    push_if(&mut bold, has_segoe_bold, "segoe_bold");
    push_if(&mut bold, has_leelaw_bold, "leelaw_bold");
    push_if(&mut bold, has_tahoma_bold, "tahoma_bold");
    for fallback in &proportional {
        push_if(&mut bold, true, fallback);
    }

    let mut mono = Vec::new();
    push_if(&mut mono, has_consola, "consola");
    for fallback in &proportional {
        push_if(&mut mono, true, fallback);
    }

    let mut mono_bold = Vec::new();
    push_if(&mut mono_bold, has_consola_bold, "consola_bold");
    push_if(&mut mono_bold, has_consola, "consola");
    for fallback in &bold {
        push_if(&mut mono_bold, true, fallback);
    }

    let mut defs = FontDefinitions::empty();
    defs.font_data = font_data;
    defs.families.insert(FontFamily::Proportional, proportional);
    defs.families.insert(FontFamily::Monospace, mono);
    defs.families.insert(semibold_family(), semibold);
    defs.families.insert(bold_family(), bold);
    defs.families.insert(mono_bold_family(), mono_bold);
    ctx.set_fonts(defs);
    Ok(())
}

fn load_font_file(path: &Path) -> Option<Vec<u8>> {
    std::fs::read(path).ok().filter(|bytes| !bytes.is_empty())
}

/// Apply theme colors, widget states, and ultra-thin floating scrollbar style to `egui::Context`.
pub fn apply_theme(ctx: &egui::Context, p: Palette) {
    let mut visuals = match p.mode {
        ThemeMode::Light => Visuals::light(),
        ThemeMode::Dark => Visuals::dark(),
    };

    visuals.panel_fill = p.bg_app;
    visuals.window_fill = p.bg_card;
    visuals.extreme_bg_color = p.bg_input;
    visuals.text_edit_bg_color = Some(p.bg_input);
    visuals.override_text_color = Some(p.text_primary);
    visuals.window_shadow = p.shadow_sheet;
    visuals.popup_shadow = p.shadow_card;
    visuals.window_stroke = Stroke::new(1.0, p.border);
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.selection.bg_fill = Palette::with_alpha(p.accent_bright, 72);
    visuals.selection.stroke = Stroke::new(1.5, p.accent_bright);

    visuals.widgets.noninteractive.bg_fill = p.bg_card;
    visuals.widgets.noninteractive.weak_bg_fill = p.bg_subtle;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.noninteractive.corner_radius = ITEM_RADIUS;

    visuals.widgets.inactive.bg_fill = p.bg_input;
    visuals.widgets.inactive.weak_bg_fill = p.bg_subtle;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.inactive.corner_radius = ITEM_RADIUS;

    visuals.widgets.hovered.bg_fill = p.bg_subtle;
    visuals.widgets.hovered.weak_bg_fill = p.bg_subtle;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.hovered.corner_radius = ITEM_RADIUS;

    visuals.widgets.active.bg_fill = p.bg_subtle;
    visuals.widgets.active.weak_bg_fill = p.bg_subtle;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.active.bg_stroke = Stroke::new(1.5, p.accent_bright);
    visuals.widgets.active.corner_radius = ITEM_RADIUS;

    visuals.widgets.open.bg_fill = p.bg_card;
    visuals.widgets.open.weak_bg_fill = p.bg_subtle;
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.open.bg_stroke = Stroke::new(1.5, p.accent_bright);
    visuals.widgets.open.corner_radius = ITEM_RADIUS;

    let mut scroll = ScrollStyle::thin();
    scroll.floating = true;
    scroll.bar_width = 4.0;
    scroll.handle_min_length = 28.0;
    scroll.bar_inner_margin = 2.0;
    scroll.bar_outer_margin = 2.0;

    let egui_theme = match p.mode {
        ThemeMode::Light => egui::Theme::Light,
        ThemeMode::Dark => egui::Theme::Dark,
    };
    let mut style = (*ctx.style_of(egui_theme)).clone();
    style.visuals = visuals;
    style.spacing.scroll = scroll;
    style.spacing.item_spacing = egui::vec2(6.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    style.spacing.interact_size = egui::vec2(28.0, 28.0);
    style.animation_time = 0.18;

    ctx.set_theme(egui_theme);
    ctx.set_style_of(egui_theme, style);
    ctx.tessellation_options_mut(|opts| {
        opts.feathering = true;
        opts.feathering_size_in_pixels = 1.0;
        opts.round_text_to_pixels = true;
        opts.round_rects_to_pixels = true;
        opts.bezier_tolerance = 0.08;
    });
}
