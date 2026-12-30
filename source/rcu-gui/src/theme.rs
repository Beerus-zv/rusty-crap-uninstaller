//! Visual system for `rcu-gui`: palette tokens, egui style application,
//! Windows font loading and small widget helpers shared across views.

use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, RichText, Shadow,
    Stroke, TextStyle, ThemePreference, Ui, Visuals,
};

use crate::settings::WindowTheme;

pub const RADIUS_PANEL: u8 = 8;
pub const RADIUS_CONTROL: u8 = 6;
pub const ROW_HEIGHT: f32 = 26.0;
pub const HEADER_HEIGHT: f32 = 30.0;
pub const TABLE_FONT: f32 = 12.5;

const FONT_KEY: &str = "bcu_fonts_installed";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub dark: bool,
    pub background: Color32,
    pub panel: Color32,
    pub elevated: Color32,
    pub input: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub on_accent: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub danger: Color32,
    pub row_hover: Color32,
    pub selection: Color32,
    pub selection_text: Color32,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

impl Palette {
    pub const fn for_dark(dark: bool) -> Self {
        if dark {
            Self {
                dark: true,
                background: rgb(0x0F, 0x14, 0x1B),
                panel: rgb(0x15, 0x1C, 0x26),
                elevated: rgb(0x1C, 0x25, 0x32),
                input: rgb(0x0C, 0x11, 0x18),
                border: rgb(0x26, 0x32, 0x41),
                text: rgb(0xE6, 0xED, 0xF7),
                muted: rgb(0x8A, 0x99, 0xAD),
                accent: rgb(0x3B, 0x82, 0xF6),
                accent_hover: rgb(0x60, 0xA5, 0xFA),
                on_accent: Color32::WHITE,
                success: rgb(0x2E, 0xA8, 0x6B),
                warning: rgb(0xD9, 0x94, 0x2E),
                danger: rgb(0xE5, 0x53, 0x4B),
                row_hover: rgb(0x1A, 0x24, 0x31),
                selection: rgb(0x1D, 0x35, 0x57),
                selection_text: rgb(0xE6, 0xED, 0xF7),
            }
        } else {
            Self {
                dark: false,
                background: rgb(0xF5, 0xF7, 0xFA),
                panel: rgb(0xFF, 0xFF, 0xFF),
                elevated: rgb(0xEE, 0xF2, 0xF7),
                input: rgb(0xFF, 0xFF, 0xFF),
                border: rgb(0xD6, 0xDE, 0xE8),
                text: rgb(0x18, 0x21, 0x2F),
                muted: rgb(0x5C, 0x6B, 0x80),
                accent: rgb(0x25, 0x63, 0xEB),
                accent_hover: rgb(0x3B, 0x82, 0xF6),
                on_accent: Color32::WHITE,
                success: rgb(0x1F, 0x7A, 0x4C),
                warning: rgb(0xB2, 0x6A, 0x00),
                danger: rgb(0xC0, 0x2B, 0x2B),
                row_hover: rgb(0xED, 0xF2, 0xF9),
                selection: rgb(0xDB, 0xEA, 0xFE),
                selection_text: rgb(0x18, 0x21, 0x2F),
            }
        }
    }

    /// Blend `overlay` over `base` at `alpha` (0..=1).
    pub fn tint(base: Color32, overlay: Color32, alpha: f32) -> Color32 {
        let a = alpha.clamp(0.0, 1.0);
        let mix = |b: u8, o: u8| -> u8 {
            (b as f32 * (1.0 - a) + o as f32 * a).round().clamp(0.0, 255.0) as u8
        };
        Color32::from_rgb(
            mix(base.r(), overlay.r()),
            mix(base.g(), overlay.g()),
            mix(base.b(), overlay.b()),
        )
    }
}

pub fn current(ui: &Ui) -> Palette {
    Palette::for_dark(ui.visuals().dark_mode)
}

/// Apply a theme preference: install fonts once, set egui's theme
/// preference, and style both dark and light palettes.
pub fn apply(ctx: &egui::Context, theme: WindowTheme) {
    install_fonts(ctx);
    ctx.set_theme(match theme {
        WindowTheme::Dark => ThemePreference::Dark,
        WindowTheme::Light => ThemePreference::Light,
        WindowTheme::System => ThemePreference::System,
    });
    ctx.all_styles_mut(|style| {
        let palette = Palette::for_dark(style.visuals.dark_mode);
        style_for(style, palette);
    });
}

fn install_fonts(ctx: &egui::Context) {
    if ctx.memory(|m| m.data.get_temp::<bool>(egui::Id::unique(FONT_KEY))) == Some(true) {
        return;
    }
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".to_string());
    let path = std::path::Path::new(&windir)
        .join("Fonts")
        .join("segoeui.ttf");
    if let Ok(bytes) = std::fs::read(&path) {
        let mut fonts = FontDefinitions::default();
        fonts.font_data.insert(
            "segoe_ui".to_string(),
            std::sync::Arc::new(FontData::from_owned(bytes)),
        );
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "segoe_ui".to_string());
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .push("segoe_ui".to_string());
        ctx.set_fonts(fonts);
    }
    ctx.memory_mut(|m| m.data.insert_temp(egui::Id::unique(FONT_KEY), true));
}

fn style_for(style: &mut egui::Style, p: Palette) {
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.window_margin = Margin::same(12);
    style.spacing.menu_margin = Margin::same(8);
    style.spacing.scroll = egui::style::ScrollStyle::thin();

    style.text_styles.insert(TextStyle::Body, FontId::proportional(13.5));
    style.text_styles.insert(TextStyle::Button, FontId::proportional(13.5));
    style.text_styles.insert(TextStyle::Heading, FontId::proportional(16.0));
    style.text_styles.insert(TextStyle::Monospace, FontId::monospace(12.5));
    style.text_styles.insert(TextStyle::Small, FontId::proportional(11.0));

    let v = &mut style.visuals;
    *v = Visuals::dark();
    if !p.dark {
        *v = Visuals::light();
    }
    v.dark_mode = p.dark;
    v.override_text_color = None;
    v.weak_text_color = Some(p.muted);
    v.panel_fill = p.panel;
    v.window_fill = p.panel;
    v.extreme_bg_color = p.input;
    v.text_edit_bg_color = Some(p.input);
    v.faint_bg_color = p.elevated;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.window_corner_radius = CornerRadius::same(RADIUS_PANEL);
    v.menu_corner_radius = CornerRadius::same(RADIUS_CONTROL);
    v.window_shadow = Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(if p.dark { 90 } else { 35 }),
    };
    v.popup_shadow = v.window_shadow;
    v.hyperlink_color = p.accent;
    v.warn_fg_color = p.warning;
    v.error_fg_color = p.danger;
    v.selection.bg_fill = p.accent;
    v.selection.stroke = Stroke::new(1.0, p.on_accent);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.panel;
    w.noninteractive.weak_bg_fill = p.panel;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    w.noninteractive.corner_radius = CornerRadius::same(RADIUS_PANEL);

    w.inactive.bg_fill = p.elevated;
    w.inactive.weak_bg_fill = p.elevated;
    w.inactive.bg_stroke = Stroke::new(1.0, p.border);
    w.inactive.fg_stroke = Stroke::new(1.0, p.text);
    w.inactive.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    w.hovered.bg_fill = p.row_hover;
    w.hovered.weak_bg_fill = p.row_hover;
    w.hovered.bg_stroke = Stroke::new(1.0, p.accent_hover);
    w.hovered.fg_stroke = Stroke::new(1.0, p.text);
    w.hovered.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    w.active.bg_fill = p.accent;
    w.active.weak_bg_fill = p.accent;
    w.active.bg_stroke = Stroke::new(1.0, p.accent);
    w.active.fg_stroke = Stroke::new(1.0, p.text);
    w.active.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    w.open.bg_fill = p.elevated;
    w.open.weak_bg_fill = p.elevated;
    w.open.bg_stroke = Stroke::new(1.0, p.accent);
    w.open.fg_stroke = Stroke::new(1.0, p.text);
    w.open.corner_radius = CornerRadius::same(RADIUS_CONTROL);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
}

/// Themed button: Primary is solid accent, Secondary is bordered, Ghost is
/// hover-only. Disabled state is handled by `add_enabled`.
pub fn button(
    ui: &mut Ui,
    kind: ButtonKind,
    enabled: bool,
    text: impl Into<egui::WidgetText>,
) -> egui::Response {
    let p = current(ui);
    let text = text.into();
    ui.scope(|ui| {
        let v = ui.visuals_mut();
        v.override_text_color = None;
        match kind {
            ButtonKind::Primary => {
                v.override_text_color = Some(p.on_accent);
                v.widgets.inactive.weak_bg_fill = p.accent;
                v.widgets.inactive.bg_fill = p.accent;
                v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.accent);
                v.widgets.inactive.fg_stroke = Stroke::new(1.0, p.on_accent);
                v.widgets.hovered.weak_bg_fill = p.accent_hover;
                v.widgets.hovered.bg_fill = p.accent_hover;
                v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent_hover);
                v.widgets.hovered.fg_stroke = Stroke::new(1.0, p.on_accent);
                v.widgets.active.weak_bg_fill = p.accent_hover;
                v.widgets.active.bg_fill = p.accent_hover;
                v.widgets.active.bg_stroke = Stroke::new(1.0, p.on_accent);
                v.widgets.active.fg_stroke = Stroke::new(1.0, p.on_accent);
            }
            ButtonKind::Secondary => {
                v.widgets.inactive.weak_bg_fill = p.elevated;
                v.widgets.inactive.bg_fill = p.elevated;
                v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
                v.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text);
                v.widgets.hovered.weak_bg_fill = p.row_hover;
                v.widgets.hovered.bg_fill = p.row_hover;
                v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent_hover);
                v.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text);
                v.widgets.active.weak_bg_fill = p.selection;
                v.widgets.active.bg_fill = p.selection;
                v.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
                v.widgets.active.fg_stroke = Stroke::new(1.0, p.selection_text);
            }
            ButtonKind::Ghost => {
                let clear = Color32::TRANSPARENT;
                v.widgets.inactive.weak_bg_fill = clear;
                v.widgets.inactive.bg_fill = clear;
                v.widgets.inactive.bg_stroke = Stroke::NONE;
                v.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text);
                v.widgets.hovered.weak_bg_fill = p.row_hover;
                v.widgets.hovered.bg_fill = p.row_hover;
                v.widgets.hovered.bg_stroke = Stroke::NONE;
                v.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text);
                v.widgets.active.weak_bg_fill = p.selection;
                v.widgets.active.bg_fill = p.selection;
                v.widgets.active.bg_stroke = Stroke::NONE;
                v.widgets.active.fg_stroke = Stroke::new(1.0, p.selection_text);
            }
        }
        ui.add_enabled(
            enabled,
            egui::Button::new(text)
                .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                .frame(true),
        )
    })
    .inner
}

/// Uppercase, muted section label used in the sidebar and dialogs.
pub fn section_header(ui: &mut Ui, text: &str) {
    let p = current(ui);
    ui.label(
        RichText::new(text.to_uppercase())
            .size(11.0)
            .strong()
            .color(p.muted),
    );
}

/// Small rounded accent-tinted pill for inline counts.
pub fn pill(ui: &mut Ui, text: &str) -> egui::Response {
    let p = current(ui);
    let font = FontId::proportional(11.5);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font, p.accent);
    let size = egui::vec2(galley.size().x + 16.0, galley.size().y + 6.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        let bg = Palette::tint(p.panel, p.accent, if p.dark { 0.28 } else { 0.14 });
        ui.painter()
            .rect_filled(rect, CornerRadius::same(9), bg);
        let pos = rect.center() - galley.size() / 2.0;
        ui.painter().galley(pos, galley, p.accent);
    }
    response
}

/// Rounded elevated card with border and inner padding.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    let p = current(ui);
    egui::Frame::new()
        .fill(p.elevated)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(RADIUS_PANEL))
        .inner_margin(Margin::same(16))
        .show(ui, add)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_palette_matches_tokens() {
        let p = Palette::for_dark(true);
        assert_eq!(p.background, Color32::from_rgb(0x0F, 0x14, 0x1B));
        assert_eq!(p.panel, Color32::from_rgb(0x15, 0x1C, 0x26));
        assert_eq!(p.accent, Color32::from_rgb(0x3B, 0x82, 0xF6));
        assert_eq!(p.selection_text, Color32::from_rgb(0xE6, 0xED, 0xF7));
    }

    #[test]
    fn light_palette_matches_tokens() {
        let p = Palette::for_dark(false);
        assert_eq!(p.background, Color32::from_rgb(0xF5, 0xF7, 0xFA));
        assert_eq!(p.accent, Color32::from_rgb(0x25, 0x63, 0xEB));
    }

    #[test]
    fn apply_sets_dark_and_light_styles() {
        let ctx = egui::Context::default();
        apply(&ctx, WindowTheme::Dark);
        assert!(ctx.global_style().visuals.dark_mode);
        assert_eq!(
            ctx.global_style().visuals.panel_fill,
            Palette::for_dark(true).panel
        );
        apply(&ctx, WindowTheme::Light);
        assert!(!ctx.global_style().visuals.dark_mode);
        assert_eq!(
            ctx.global_style().visuals.panel_fill,
            Palette::for_dark(false).panel
        );
    }

    #[test]
    fn tint_blends_channels() {
        let c = Palette::tint(Color32::BLACK, Color32::WHITE, 0.5);
        assert_eq!(c, Color32::from_rgb(128, 128, 128));
        let c = Palette::tint(Color32::BLACK, Color32::WHITE, 0.0);
        assert_eq!(c, Color32::BLACK);
    }
}
