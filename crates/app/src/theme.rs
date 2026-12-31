//! Colours and widget styling. One palette per mode; everything visual reads from here.

use egui::{Color32, CornerRadius, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle, Vec2};

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub card_hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub text_weak: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub ok: Color32,
    pub warn: Color32,
    pub error: Color32,
    pub canvas: Color32,
    pub canvas_dots: Color32,
    pub table: Color32,
    pub table_edge: Color32,
    pub table_grid: Color32,
    pub ballast: Color32,
    pub ballast_edge: Color32,
    pub tie: Color32,
    pub rail: Color32,
    pub open_end: Color32,
}

pub const LIGHT: Palette = Palette {
    dark: false,
    bg: Color32::from_rgb(0xF6, 0xF6, 0xF4),
    panel: Color32::from_rgb(0xFB, 0xFB, 0xFA),
    card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    card_hover: Color32::from_rgb(0xF0, 0xF4, 0xFF),
    border: Color32::from_rgb(0xE3, 0xE3, 0xDF),
    text: Color32::from_rgb(0x1F, 0x23, 0x28),
    text_weak: Color32::from_rgb(0x6B, 0x72, 0x7B),
    accent: Color32::from_rgb(0x25, 0x63, 0xEB),
    accent_soft: Color32::from_rgba_premultiplied(0x08, 0x16, 0x34, 0x38),
    ok: Color32::from_rgb(0x16, 0xA3, 0x4A),
    warn: Color32::from_rgb(0xE8, 0x8A, 0x0C),
    error: Color32::from_rgb(0xDC, 0x26, 0x26),
    canvas: Color32::from_rgb(0xEC, 0xEC, 0xE8),
    canvas_dots: Color32::from_rgb(0xD4, 0xD4, 0xCE),
    table: Color32::from_rgb(0xDD, 0xE7, 0xD2),
    table_edge: Color32::from_rgb(0xA9, 0xB9, 0x98),
    table_grid: Color32::from_rgb(0xCF, 0xDC, 0xC2),
    ballast: Color32::from_rgb(0xB8, 0xB3, 0xAA),
    ballast_edge: Color32::from_rgb(0x9C, 0x96, 0x8C),
    tie: Color32::from_rgb(0x6E, 0x58, 0x48),
    rail: Color32::from_rgb(0x4A, 0x50, 0x58),
    open_end: Color32::from_rgb(0xF5, 0x9E, 0x0B),
};

pub const DARK: Palette = Palette {
    dark: true,
    bg: Color32::from_rgb(0x17, 0x19, 0x1C),
    panel: Color32::from_rgb(0x1D, 0x20, 0x24),
    card: Color32::from_rgb(0x25, 0x29, 0x2E),
    card_hover: Color32::from_rgb(0x2B, 0x33, 0x45),
    border: Color32::from_rgb(0x33, 0x38, 0x3F),
    text: Color32::from_rgb(0xE6, 0xE8, 0xEB),
    text_weak: Color32::from_rgb(0x9A, 0xA1, 0xAB),
    accent: Color32::from_rgb(0x5B, 0x8D, 0xF6),
    accent_soft: Color32::from_rgba_premultiplied(0x22, 0x35, 0x5D, 0x60),
    ok: Color32::from_rgb(0x34, 0xC7, 0x6A),
    warn: Color32::from_rgb(0xF5, 0xA5, 0x24),
    error: Color32::from_rgb(0xF8, 0x71, 0x71),
    canvas: Color32::from_rgb(0x13, 0x15, 0x18),
    canvas_dots: Color32::from_rgb(0x26, 0x2A, 0x30),
    table: Color32::from_rgb(0x24, 0x2E, 0x24),
    table_edge: Color32::from_rgb(0x46, 0x5A, 0x44),
    table_grid: Color32::from_rgb(0x2C, 0x38, 0x2C),
    ballast: Color32::from_rgb(0x5C, 0x59, 0x54),
    ballast_edge: Color32::from_rgb(0x6E, 0x6A, 0x63),
    tie: Color32::from_rgb(0x8A, 0x70, 0x5C),
    rail: Color32::from_rgb(0xC9, 0xCE, 0xD4),
    open_end: Color32::from_rgb(0xF5, 0xA5, 0x24),
};

/// Colours changed by the user, by name, for the light and the dark theme.
pub type Chosen = [std::collections::BTreeMap<String, [u8; 3]>; 2];

impl Palette {
    /// The colours of the plan that can be chosen, with the names they are kept under.
    pub fn plan(&mut self) -> [(&'static str, &mut Color32); 8] {
        [
            ("canvas", &mut self.canvas),
            ("dots", &mut self.canvas_dots),
            ("table", &mut self.table),
            ("ballast", &mut self.ballast),
            ("ties", &mut self.tie),
            ("rails", &mut self.rail),
            ("ends", &mut self.open_end),
            ("accent", &mut self.accent),
        ]
    }

    pub fn plan_label(name: &str) -> &'static str {
        match name {
            "canvas" => lang::tr!("Fond", "Background", "Hintergrund"),
            "dots" => lang::tr!("Points du fond", "Dots of the background", "Punkte des Hintergrunds"),
            "table" => lang::tr!("Table", "Table", "Platte"),
            "ballast" => lang::tr!("Ballast", "Ballast", "Schotter"),
            "ties" => lang::tr!("Traverses", "Sleepers", "Schwellen"),
            "rails" => lang::tr!("Rails", "Rails", "Schienen"),
            "ends" => lang::tr!("Extrémités libres", "Free ends", "Freie Enden"),
            _ => lang::tr!("Sélection et boutons", "Selection and buttons", "Auswahl und Schaltflächen"),
        }
    }
}

pub fn palette(dark: bool, chosen: &Chosen) -> Palette {
    let mut p = if dark { DARK } else { LIGHT };
    for (name, c) in p.plan() {
        if let Some([r, g, b]) = chosen[usize::from(dark)].get(name) {
            *c = Color32::from_rgb(*r, *g, *b);
        }
    }
    p
}

pub fn apply(ctx: &egui::Context, p: &Palette) {
    let mut visuals = if p.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    visuals.panel_fill = p.panel;
    visuals.window_fill = p.card;
    visuals.window_stroke = Stroke::new(1.0, p.border);
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.menu_corner_radius = CornerRadius::same(10);
    visuals.window_shadow = Shadow { offset: [0, 6], blur: 24, spread: 0, color: Color32::from_black_alpha(40) };
    visuals.popup_shadow = Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(36) };
    visuals.extreme_bg_color = p.card;
    visuals.faint_bg_color = p.bg;
    visuals.hyperlink_color = p.accent;
    visuals.selection.bg_fill = p.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0, p.accent);
    visuals.warn_fg_color = p.warn;
    visuals.error_fg_color = p.error;
    visuals.override_text_color = Some(p.text);

    let r = CornerRadius::same(8);
    let w = &mut visuals.widgets;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    w.noninteractive.corner_radius = r;
    // boxes to tick and slider rails: they must show on a card
    w.inactive.bg_fill = p.border;
    w.inactive.weak_bg_fill = p.card;
    w.inactive.bg_stroke = Stroke::new(1.0, p.border);
    w.inactive.corner_radius = r;
    w.hovered.bg_fill = p.card_hover;
    w.hovered.weak_bg_fill = p.card_hover;
    w.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    w.hovered.corner_radius = r;
    w.active.bg_fill = p.accent_soft;
    w.active.weak_bg_fill = p.accent_soft;
    w.active.bg_stroke = Stroke::new(1.0, p.accent);
    w.active.corner_radius = r;
    w.open.corner_radius = r;

    ctx.set_visuals(visuals);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = Vec2::new(8.0, 6.0);
        s.spacing.button_padding = Vec2::new(10.0, 5.0);
        s.spacing.window_margin = Margin::same(14);
        s.spacing.menu_margin = Margin::same(8);
        s.spacing.interact_size.y = 26.0;
        s.text_styles = [
            (TextStyle::Heading, FontId::new(18.0, FontFamily::Proportional)),
            (TextStyle::Body, FontId::new(13.5, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(13.5, FontFamily::Proportional)),
            (TextStyle::Small, FontId::new(11.0, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace)),
        ]
        .into();
    });
}
