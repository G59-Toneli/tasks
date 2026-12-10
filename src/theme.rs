//! Design tokens. Every size comes from a rule, not from taste:
//!
//! - Grid: 4 pt base unit. All spacing is a multiple of `U`.
//! - Control height: `line_height + 2 * vertical_padding`.
//! - Button horizontal padding: `3 * vertical_padding` (optical balance for short labels).
//! - Concentric radius: `inner_radius = outer_radius - padding` (never below `MIN_RADIUS`).
//! - Type: Inter (closest open match to SF Pro). Body 13, title 15, large title 28;
//!   line height = size * ~1.5 rounded to the 4 pt grid, tighter for display.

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
pub const FS_H1: f32 = 28.0; // line 32, Apple large-title size
pub const H1_TRACKING: f32 = -0.6; // Inter wants ~-2% tracking at display sizes
pub const LH_BODY: f32 = s(5.0); // 20
pub const LH_H1: f32 = s(8.0); // 32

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
/// Primary/ghost buttons inside a card: body line + 2 × CTRL_PAD_Y = 28.
pub const BTN_H: f32 = LH_BODY + 2.0 * CTRL_PAD_Y;
/// Free-standing round icon button (theme toggle): same height as the large title line.
pub const ICON_BTN: f32 = LH_H1; // 32 → radius 16 (a circle: nothing encloses it)
/// Keycap hint: one body line tall, radius concentric with the card it sits in.
pub const KEYCAP: f32 = LH_BODY; // 20
// Toast: pill. height = body line + 2 × 8, radius = height / 2.
pub const TOAST_PAD_X: f32 = s(4.0); // 16
pub const TOAST_PAD_Y: f32 = s(2.0); // 8
/// Menus: items keep CTRL_RADIUS; the menu is concentric around them.
pub const MENU_PAD: f32 = s(1.0); // 4
pub const MENU_RADIUS: f32 = CTRL_RADIUS + MENU_PAD; // 10
pub const MENU_W: f32 = 220.0;
/// Text inset inside a menu row: ≥ the row radius (6), on the grid.
pub const MENU_ITEM_PAD_X: f32 = s(2.0); // 8
pub const TOAST_RADIUS: f32 = (LH_BODY + 2.0 * TOAST_PAD_Y) / 2.0; // 18

// ── Color: Apple monochrome, light and dark. ─────────────────────────────
// Light anchors: white #FFFFFF, paper #F5F5F7, ink #1D1D1F (apple.com).
// Dark mirrors them: page #000000, tile #1D1D1F, text #F5F5F7.
// Every other tone is one of Apple's own gray steps between the anchors.
pub struct Palette {
    pub bg: Color32,       // page
    pub card: Color32,     // tile on the page
    pub sub: Color32,      // sub-card inside a tile: one tone step away
    pub text: Color32,     // primary text, "done" fill, primary button
    pub on_text: Color32,  // content drawn on `text` (tick, primary label)
    pub muted: Color32,    // secondary text
    pub faint: Color32,    // tertiary text, hints
    pub line: Color32,     // strokes, focus ring, open checkbox
    pub fill: Color32,     // hovered / pressed fill
}

pub const LIGHT: Palette = Palette {
    bg: Color32::from_rgb(0xF5, 0xF5, 0xF7),
    card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    sub: Color32::from_rgb(0xF5, 0xF5, 0xF7),
    text: Color32::from_rgb(0x1D, 0x1D, 0x1F),
    on_text: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    muted: Color32::from_rgb(0x6E, 0x6E, 0x73),
    faint: Color32::from_rgb(0x86, 0x86, 0x8B),
    line: Color32::from_rgb(0xD2, 0xD2, 0xD7),
    fill: Color32::from_rgb(0xE8, 0xE8, 0xED),
};

pub const DARK: Palette = Palette {
    bg: Color32::from_rgb(0x00, 0x00, 0x00),
    card: Color32::from_rgb(0x1D, 0x1D, 0x1F),
    sub: Color32::from_rgb(0x2C, 0x2C, 0x2E),
    text: Color32::from_rgb(0xF5, 0xF5, 0xF7),
    on_text: Color32::from_rgb(0x1D, 0x1D, 0x1F),
    muted: Color32::from_rgb(0xA1, 0xA1, 0xA6),
    faint: Color32::from_rgb(0x6E, 0x6E, 0x73),
    line: Color32::from_rgb(0x42, 0x42, 0x45),
    fill: Color32::from_rgb(0x33, 0x33, 0x36),
};

static IS_DARK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_dark(dark: bool) {
    IS_DARK.store(dark, std::sync::atomic::Ordering::Relaxed);
}
pub fn is_dark() -> bool {
    IS_DARK.load(std::sync::atomic::Ordering::Relaxed)
}
/// The active palette.
pub fn p() -> &'static Palette {
    if is_dark() { &DARK } else { &LIGHT }
}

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

/// Inter, embedded (OFL, see assets/fonts/Inter-LICENSE.txt): the app looks the same
/// on any machine. egui's built-in fonts stay as fallback for missing glyphs.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (key, bytes) in [
        ("inter-regular", &include_bytes!("../assets/fonts/Inter-Regular.ttf")[..]),
        ("inter-medium", &include_bytes!("../assets/fonts/Inter-Medium.ttf")[..]),
        ("inter-semibold", &include_bytes!("../assets/fonts/Inter-SemiBold.ttf")[..]),
    ] {
        fonts.font_data.insert(key.into(), egui::FontData::from_static(bytes).into());
    }
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    let family = |primary: &str| {
        let mut v = vec![primary.to_string()];
        v.extend(fallback.iter().cloned());
        v
    };
    fonts.families.insert(FontFamily::Proportional, family("inter-regular"));
    fonts.families.insert(FontFamily::Name("medium".into()), family("inter-medium"));
    fonts.families.insert(FontFamily::Name("semibold".into()), family("inter-semibold"));
    ctx.set_fonts(fonts);
}

/// Overrides every egui default that would otherwise inject off-grid values.
pub fn apply(ctx: &egui::Context) {
    let c = p();
    ctx.set_visuals(if is_dark() { egui::Visuals::dark() } else { egui::Visuals::light() });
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
        sp.menu_margin = m(MENU_PAD);
        sp.menu_spacing = 0.0;
        sp.indent = s(4.0);
        sp.icon_width = CHECK_D_SUB;
        sp.icon_spacing = s(2.0);
        sp.scroll = egui::style::ScrollStyle::floating();
        sp.scroll.bar_width = s(2.0);

        let v = &mut st.visuals;
        v.override_text_color = None;
        v.panel_fill = c.bg;
        v.window_fill = c.card;
        v.extreme_bg_color = c.card;
        v.faint_bg_color = c.sub;
        v.window_corner_radius = r(CARD_RADIUS);
        v.menu_corner_radius = r(MENU_RADIUS);
        v.window_stroke = Stroke::new(HAIRLINE, c.line);
        v.window_shadow = egui::Shadow::NONE;
        // Floating surfaces get the only shadow in the app: they sit above the page.
        v.popup_shadow = egui::Shadow {
            offset: [0, 4],
            blur: 16,
            spread: 0,
            color: Color32::from_black_alpha(if is_dark() { 140 } else { 28 }),
        };
        v.selection = Selection {
            bg_fill: c.fill,
            stroke: Stroke::new(HAIRLINE, c.text),
        };
        v.text_cursor.stroke = Stroke::new(1.5, c.text);
        v.hyperlink_color = c.text;

        let w = &mut v.widgets;
        let hairline_sep = Stroke::new(HAIRLINE, c.fill);
        for (state, fill, stroke, fg) in [
            (&mut w.noninteractive, Color32::TRANSPARENT, Stroke::NONE, c.muted),
            (&mut w.inactive, Color32::TRANSPARENT, Stroke::NONE, c.muted),
            (&mut w.hovered, c.fill, Stroke::NONE, c.text),
            (&mut w.active, c.line, Stroke::NONE, c.text),
            (&mut w.open, c.fill, Stroke::NONE, c.text),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = stroke;
            state.fg_stroke = Stroke::new(HAIRLINE, fg);
            state.corner_radius = r(CTRL_RADIUS);
            state.expansion = 0.0;
        }
        // Separators draw with the non-interactive stroke.
        w.noninteractive.bg_stroke = hairline_sep;
    });
}
