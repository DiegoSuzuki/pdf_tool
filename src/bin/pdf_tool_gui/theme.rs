//! Cores, fontes e medidas da interface.

use eframe::egui::{self, Color32, CornerRadius, FontData, FontFamily, FontId, RichText, Stroke, TextStyle, Theme, Visuals, vec2};
use std::sync::Arc;

pub const RADIUS: u8 = 5;

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub side: Color32,
    pub raise: Color32,
    pub line: Color32,
    pub ctl: Color32,
    pub ink: Color32,
    pub dim: Color32,
    pub acc: Color32,
    pub acc_ink: Color32,
    pub sel: Color32,
    pub err: Color32,
    pub err_bg: Color32,
    pub ok: Color32,
    pub ok_bg: Color32,
    pub toast: Color32,
    pub toast_ink: Color32,
    pub toast_act: Color32,
}

const fn c(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

const LIGHT: Palette = Palette {
    bg: c(0xffffff),
    side: c(0xf1f4f8),
    raise: c(0xf7f9fb),
    line: c(0xd6dde6),
    ctl: c(0x7d8997),
    ink: c(0x18212c),
    dim: c(0x536070),
    acc: c(0x1d56c9),
    acc_ink: c(0xffffff),
    sel: c(0xdfe9fc),
    err: c(0xb3202a),
    err_bg: c(0xfdecec),
    ok: c(0x17693c),
    ok_bg: c(0xe6f5ec),
    toast: c(0x222c38),
    toast_ink: c(0xffffff),
    toast_act: c(0xa9c6ff),
};

const DARK: Palette = Palette {
    bg: c(0x1c222a),
    side: c(0x161b22),
    raise: c(0x232a34),
    line: c(0x38424f),
    ctl: c(0x8290a1),
    ink: c(0xe9eef4),
    dim: c(0xa6b2c0),
    acc: c(0x8db4ff),
    acc_ink: c(0x0c1c3a),
    sel: c(0x263a5e),
    err: c(0xff9c9c),
    err_bg: c(0x43232a),
    ok: c(0x86d9a6),
    ok_bg: c(0x1d3a2b),
    toast: c(0xe9eef4),
    toast_ink: c(0x18212c),
    toast_act: c(0x1d4fb8),
};

pub fn palette(ui: &egui::Ui) -> Palette {
    if ui.visuals().dark_mode { DARK } else { LIGHT }
}

fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

pub fn font(size: f32, bold: bool) -> FontId {
    FontId::new(size, if bold { semibold() } else { FontFamily::Proportional })
}

pub fn strong(text: impl Into<String>) -> RichText {
    RichText::new(text).family(semibold())
}

pub fn title(text: impl Into<String>) -> RichText {
    strong(text).size(22.0)
}

pub fn install(ctx: &egui::Context) {
    install_fonts(ctx);
    ctx.set_visuals_of(Theme::Light, visuals(Visuals::light(), &LIGHT));
    ctx.set_visuals_of(Theme::Dark, visuals(Visuals::dark(), &DARK));
    ctx.all_styles_mut(|s| {
        s.text_styles.insert(TextStyle::Body, FontId::proportional(14.0));
        s.text_styles.insert(TextStyle::Button, FontId::proportional(14.0));
        s.text_styles.insert(TextStyle::Small, FontId::proportional(12.0));
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(14.0, 6.0);
        s.spacing.interact_size.y = 24.0;
        s.spacing.icon_width = 16.0;
        s.spacing.icon_spacing = 8.0;
        s.spacing.icon_width_inner = 8.0;
        s.interaction.selectable_labels = false;
    });
    ctx.set_theme(egui::ThemePreference::System);
}

/// Usa a fonte do Windows; sem ela, fica a fonte embutida do egui.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    let dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let mut add = |family: FontFamily, file: &str| {
        let mut names = fallback.clone();
        if let Ok(bytes) = std::fs::read(format!("{dir}\\Fonts\\{file}")) {
            fonts.font_data.insert(file.into(), Arc::new(FontData::from_owned(bytes)));
            names.insert(0, file.into());
        }
        fonts.families.insert(family, names);
    };
    add(FontFamily::Proportional, "segoeui.ttf");
    add(semibold(), "seguisb.ttf");
    ctx.set_fonts(fonts);
}

fn visuals(mut v: Visuals, p: &Palette) -> Visuals {
    v.panel_fill = p.bg;
    v.window_fill = p.bg;
    v.window_stroke = Stroke::new(1.0, p.line);
    v.window_corner_radius = CornerRadius::same(8);
    v.extreme_bg_color = p.bg;
    v.weak_text_color = Some(p.dim);
    v.error_fg_color = p.err;
    v.selection.bg_fill = p.sel;
    v.selection.stroke = Stroke::new(1.0, p.acc);

    let w = &mut v.widgets;
    for (state, fill, edge) in [
        (&mut w.noninteractive, p.bg, p.line),
        (&mut w.inactive, p.bg, p.ctl),
        (&mut w.hovered, p.raise, p.ctl),
        (&mut w.active, p.sel, p.acc),
        (&mut w.open, p.sel, p.acc),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, edge);
        state.fg_stroke = Stroke::new(1.0, p.ink);
        state.corner_radius = CornerRadius::same(RADIUS);
        state.expansion = 0.0;
    }
    v
}
