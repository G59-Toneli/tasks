//! Design tokens. Every size comes from a rule, not from taste:
//!
//! - Grid: 4 pt base unit. All spacing is a multiple of `U`.
//! - Control height: `line_height + 2 * vertical_padding`.
//! - Button horizontal padding: `3 * vertical_padding` (optical balance for short labels).
//! - Concentric radius: `inner_radius = outer_radius - padding` (never below `MIN_RADIUS`).
//! - Type: modular scale with ratio ~1.125 around a 13 pt body; line height = size * ~1.5
//!   rounded to the 4 pt grid.

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Margin, Stroke, Vec2, style::Selection,
};

/// Base unit of the 4 pt grid.
pub const U: f32 = 4.0;
pub const fn s(n: f32) -> f32 {
    n * U
}

// ── Type scale (ratio 1.125, body 13) ────────────────────────────────────
pub const FS_CAPTION: f32 = 12.0; // line 16
pub const FS_BODY: f32 = 13.0; // line 20
pub const FS_TITLE: f32 = 15.0; // line 20
pub const FS_H1: f32 = 22.0; // line 28
pub const LH_BODY: f32 = s(5.0); // 20

// ── Layout ───────────────────────────────────────────────────────────────
pub const PAGE_MARGIN_X: f32 = s(6.0); // 24
pub const PAGE_MARGIN_Y: f32 = s(8.0); // 32
pub const CONTENT_MAX_W: f32 = 640.0; // ~70 characters of body text: comfortable line length
pub const CARD_GAP: f32 = s(2.0); // 8
pub const SECTION_GAP: f32 = s(6.0); // 24

// ── Card (outer) ─────────────────────────────────────────────────────────
pub const CARD_PAD: f32 = s(3.0); // 12
pub const CARD_RADIUS: f32 = 18.0;
// ── Sub-card (nested inside a card): concentric with the card ────────────
pub const MIN_RADIUS: f32 = 4.0;
pub const SUB_RADIUS: f32 = concentric(CARD_RADIUS, CARD_PAD); // 18 - 12 = 6
pub const SUB_PAD: f32 = s(2.0); // 8

/// `inner = outer - padding`, clamped so nested corners never go square.
pub const fn concentric(outer: f32, pad: f32) -> f32 {
    let r = outer - pad;
    if r < MIN_RADIUS { MIN_RADIUS } else { r }
}

// ── Controls ─────────────────────────────────────────────────────────────
pub const CTRL_PAD_Y: f32 = s(1.0); // 4
pub const CTRL_PAD_X: f32 = 3.0 * CTRL_PAD_Y; // 12: horizontal = 3 × vertical for short labels
/// Controls sit inside a card's padding area, so they are concentric with it.
pub const CTRL_RADIUS: f32 = SUB_RADIUS; // 6
// Checkbox circle ≈ 1.3 × font size (Apple Reminders proportion), and
// circle + gap lands the text column on the 4 pt grid.
pub const LH_TITLE: f32 = s(5.0); // 20
pub const CHECK_D: f32 = 20.0; // 15 × 1.3 ≈ 20
pub const CHECK_GAP: f32 = s(3.0); // 12 → text column at 32
pub const CHECK_D_SUB: f32 = 16.0; // 13 × 1.3 ≈ 16
pub const CHECK_GAP_SUB: f32 = s(2.0); // 8 → text column at 24
pub const HIT: f32 = s(6.0); // 24: minimum hit target inside dense rows

// ── Color (dark, zinc/Linear-like neutrals, one accent) ──────────────────
pub const BG: Color32 = Color32::from_rgb(0x0B, 0x0B, 0x0D);
pub const CARD: Color32 = Color32::from_rgb(0x16, 0x16, 0x19);
pub const CARD_HOVER: Color32 = Color32::from_rgb(0x19, 0x19, 0x1D);
pub const SUB: Color32 = Color32::from_rgb(0x1E, 0x1E, 0x23);
pub const BORDER: Color32 = Color32::from_rgb(0x24, 0x24, 0x29);
pub const BORDER_FOCUS: Color32 = Color32::from_rgb(0x34, 0x34, 0x3B);
pub const TEXT: Color32 = Color32::from_rgb(0xED, 0xED, 0xEF);
pub const MUTED: Color32 = Color32::from_rgb(0x8A, 0x8F, 0x98);
pub const FAINT: Color32 = Color32::from_rgb(0x5A, 0x5D, 0x66);
pub const ACCENT: Color32 = Color32::from_rgb(0x5E, 0x6A, 0xD2);
pub const DANGER: Color32 = Color32::from_rgb(0xE5, 0x48, 0x4D);

pub const HAIRLINE: f32 = 1.0;

pub fn r(v: f32) -> CornerRadius {
    CornerRadius::same(v as u8)
}
pub fn m(v: f32) -> Margin {
    Margin::same(v as i8)
}
pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

/// Loads static Lato weights from the system (nothing embedded in the binary).
/// Falls back to egui's built-in font if the files are missing.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let dir = "/usr/share/fonts/truetype/lato/";
    let mut load = |key: &str, file: &str| -> bool {
        match std::fs::read(format!("{dir}{file}")) {
            Ok(bytes) => {
                fonts
                    .font_data
                    .insert(key.into(), egui::FontData::from_owned(bytes).into());
                true
            }
            Err(_) => false,
        }
    };
    let has_reg = load("lato-regular", "Lato-Regular.ttf");
    let has_med = load("lato-medium", "Lato-Medium.ttf");
    let has_semi = load("lato-semibold", "Lato-Semibold.ttf");

    let fallback = fonts.families[&FontFamily::Proportional].clone();
    let family = |primary: Option<&str>| {
        let mut v: Vec<String> = primary.map(|p| vec![p.to_string()]).unwrap_or_default();
        v.extend(fallback.iter().cloned());
        v
    };
    let reg = has_reg.then_some("lato-regular");
    fonts.families.insert(FontFamily::Proportional, family(reg));
    fonts.families.insert(
        FontFamily::Name("medium".into()),
        family(if has_med { Some("lato-medium") } else { reg }),
    );
    fonts.families.insert(
        FontFamily::Name("semibold".into()),
        family(if has_semi { Some("lato-semibold") } else { reg }),
    );
    ctx.set_fonts(fonts);
}

/// Overrides every egui default that would otherwise inject off-grid values.
pub fn apply(ctx: &egui::Context) {
    ctx.set_visuals(egui::Visuals::dark());
    ctx.all_styles_mut(|st| {
        use egui::TextStyle::*;
        st.text_styles = [
            (Small, regular(FS_CAPTION)),
            (Body, regular(FS_BODY)),
            (Button, medium(FS_BODY)),
            (Heading, semibold(FS_H1)),
            (Monospace, FontId::monospace(FS_BODY)),
        ]
        .into();

        let sp = &mut st.spacing;
        sp.item_spacing = Vec2::new(s(2.0), s(2.0));
        sp.button_padding = Vec2::new(CTRL_PAD_X, CTRL_PAD_Y);
        // Min height = one text line, so text fields and labels share the same rhythm;
        // buttons still get `line + 2 × CTRL_PAD_Y` from their padding.
        sp.interact_size = Vec2::new(HIT, LH_BODY);
        sp.window_margin = m(CARD_PAD);
        sp.menu_margin = m(SUB_PAD);
        sp.indent = s(4.0);
        sp.icon_width = CHECK_D_SUB;
        sp.icon_spacing = s(2.0);
        sp.scroll = egui::style::ScrollStyle::floating();
        sp.scroll.bar_width = s(2.0);

        let v = &mut st.visuals;
        v.override_text_color = None;
        v.panel_fill = BG;
        v.window_fill = CARD;
        v.extreme_bg_color = CARD;
        v.faint_bg_color = SUB;
        v.window_corner_radius = r(CARD_RADIUS);
        v.menu_corner_radius = r(CARD_RADIUS);
        v.window_stroke = Stroke::new(HAIRLINE, BORDER);
        v.window_shadow = egui::Shadow::NONE;
        v.popup_shadow = egui::Shadow::NONE;
        v.selection = Selection {
            bg_fill: ACCENT.gamma_multiply(0.45),
            stroke: Stroke::new(HAIRLINE, TEXT),
        };
        v.text_cursor.stroke = Stroke::new(1.5, TEXT);
        v.hyperlink_color = ACCENT;

        let w = &mut v.widgets;
        for (state, fill, stroke, fg) in [
            (&mut w.noninteractive, Color32::TRANSPARENT, Stroke::NONE, MUTED),
            (&mut w.inactive, Color32::TRANSPARENT, Stroke::NONE, MUTED),
            (&mut w.hovered, SUB, Stroke::NONE, TEXT),
            (&mut w.active, BORDER, Stroke::NONE, TEXT),
            (&mut w.open, SUB, Stroke::NONE, TEXT),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = stroke;
            state.fg_stroke = Stroke::new(HAIRLINE, fg);
            state.corner_radius = r(CTRL_RADIUS);
            state.expansion = 0.0;
        }
    });
}
