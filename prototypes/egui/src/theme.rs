//! The roles of docs/design.md with their values, the fonts, and egui's own style made from both.

use std::sync::Arc;

use eframe::egui::style::{ScrollStyle, WidgetVisuals};
use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow,
    Stroke, TextStyle, Vec2,
};

pub struct Theme {
    pub ground: Color32,
    pub side: Color32,
    pub sheet: Color32,
    pub raised: Color32,
    pub hover: Color32,
    pub well: Color32,
    /// Under the parts of a segmented choice. In the light theme `well` is as white as `raised`,
    /// which would hide the chosen part.
    pub track: Color32,
    pub line: Color32,
    pub edge: Color32,
    pub text: Color32,
    pub quiet: Color32,
    pub hand: Color32,
    pub on_hand: Color32,
    pub curve: Color32,
    pub alert: Color32,
    pub groups: [Color32; 6],
}

const fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// Under and around every specimen: photograph, model or drawing. It is the same in both
/// themes, and so are the colours on it.
pub const MOUNT: Color32 = hex(0x696969);
pub const LANDMARK_ON_MOUNT: Color32 = hex(0xF0483A);
pub const CURVE_ON_MOUNT: Color32 = hex(0x5AA2FF);
/// Lines and the rims of numbers.
pub const DARK_ON_MOUNT: Color32 = hex(0x1F1F1F);

static DARK: Theme = Theme {
    ground: hex(0x262626),
    side: hex(0x303030),
    sheet: hex(0x2A2A2A),
    raised: hex(0x454545),
    hover: hex(0x3B3B3B),
    well: hex(0x1E1E1E),
    track: hex(0x1E1E1E),
    line: hex(0x434343),
    edge: hex(0x8A8A8A),
    text: hex(0xF1EFEB),
    quiet: hex(0xBEBCB8),
    hand: hex(0xE9E7E2),
    on_hand: hex(0x1F1F1F),
    curve: hex(0x5AA2FF),
    alert: hex(0xFF8A7D),
    groups: [
        hex(0xB891FD),
        hex(0x27C4B6),
        hex(0xE9A73D),
        hex(0x0F79E0),
        hex(0xC94A8C),
        hex(0x7F8A12),
    ],
};

static LIGHT: Theme = Theme {
    ground: hex(0xE9E9EA),
    side: hex(0xF4F4F5),
    sheet: hex(0xFFFFFF),
    raised: hex(0xFFFFFF),
    hover: hex(0xE4E4E6),
    well: hex(0xFFFFFF),
    track: hex(0xE4E4E6),
    line: hex(0xD6D6D9),
    edge: hex(0x85858A),
    text: hex(0x1B1B1D),
    quiet: hex(0x5B5B60),
    hand: hex(0x1B1B1D),
    on_hand: hex(0xFFFFFF),
    curve: hex(0x1E66F0),
    alert: hex(0xC0241A),
    groups: [
        hex(0x6B28A5),
        hex(0x00876F),
        hex(0xD57709),
        hex(0x0B96F8),
        hex(0xB16BB7),
        hex(0x883B38),
    ],
};

pub fn of(ctx: &egui::Context) -> &'static Theme {
    match ctx.theme() {
        egui::Theme::Dark => &DARK,
        egui::Theme::Light => &LIGHT,
    }
}

pub const TITLE: f32 = 24.0;
pub const HEAD: f32 = 16.0;
pub const BODY: f32 = 13.0;
pub const SMALL: f32 = 12.0;

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("strong".into()))
}

/// For names of genera and species.
pub fn italic(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("italic".into()))
}

/// The same in titles.
pub fn strong_italic(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("strong italic".into()))
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    for (name, bytes) in [
        (
            "regular",
            &include_bytes!("../../fonts/IBMPlexSansKR-Regular.ttf")[..],
        ),
        (
            "strong",
            &include_bytes!("../../fonts/IBMPlexSansKR-SemiBold.ttf")[..],
        ),
        (
            "italic",
            &include_bytes!("../../fonts/IBMPlexSans-Italic.ttf")[..],
        ),
        (
            "strong italic",
            &include_bytes!("../../fonts/IBMPlexSans-SemiBoldItalic.ttf")[..],
        ),
    ] {
        let data = Arc::new(FontData::from_static(bytes));
        fonts.font_data.insert(name.to_owned(), data);
    }
    let rest = fonts.families[&FontFamily::Proportional].clone();
    let family = |first: &[&str]| {
        let own = first.iter().map(|s| (*s).to_owned());
        own.chain(rest.iter().cloned()).collect::<Vec<_>>()
    };
    for (key, first) in [
        (FontFamily::Proportional, &["regular"][..]),
        (FontFamily::Name("strong".into()), &["strong", "regular"]),
        (FontFamily::Name("italic".into()), &["italic", "regular"]),
        (
            FontFamily::Name("strong italic".into()),
            &["strong italic", "strong"],
        ),
    ] {
        fonts.families.insert(key, family(first));
    }
    ctx.set_fonts(fonts);
    for (theme, look) in [(egui::Theme::Dark, &DARK), (egui::Theme::Light, &LIGHT)] {
        ctx.style_mut_of(theme, |style| apply(style, look));
    }
}

/// What egui draws by itself: text fields, scroll bars and tooltips.
fn apply(style: &mut egui::Style, t: &Theme) {
    for (key, size) in [
        (TextStyle::Heading, HEAD),
        (TextStyle::Body, BODY),
        (TextStyle::Button, BODY),
        (TextStyle::Small, SMALL),
    ] {
        style.text_styles.insert(key, regular(size));
    }
    style.spacing.item_spacing = Vec2::ZERO;
    style.spacing.button_padding = Vec2::new(8.0, 4.0);
    style.spacing.interact_size = Vec2::new(28.0, 28.0);
    style.spacing.menu_margin = Margin::symmetric(10, 6);
    style.spacing.scroll = ScrollStyle {
        bar_width: 8.0,
        floating_width: 4.0,
        bar_inner_margin: 2.0,
        bar_outer_margin: 2.0,
        handle_min_length: 32.0,
        foreground_color: true,
        dormant_handle_opacity: 0.35,
        active_handle_opacity: 0.6,
        active_background_opacity: 0.0,
        interact_background_opacity: 0.0,
        ..ScrollStyle::floating()
    };
    style.interaction.selectable_labels = false;
    style.interaction.tooltip_delay = 0.35;

    let v = &mut style.visuals;
    v.override_text_color = None;
    v.weak_text_color = Some(t.quiet);
    v.panel_fill = t.ground;
    v.window_fill = t.raised;
    v.window_stroke = Stroke::new(1.0, t.line);
    v.menu_corner_radius = CornerRadius::same(6);
    v.window_corner_radius = CornerRadius::same(6);
    v.popup_shadow = Shadow {
        offset: [0, 4],
        blur: 14,
        spread: 0,
        color: Color32::from_black_alpha(if v.dark_mode { 110 } else { 45 }),
    };
    v.extreme_bg_color = t.well;
    v.text_edit_bg_color = Some(t.well);
    v.selection.bg_fill = t.curve.gamma_multiply(0.45);
    v.selection.stroke = Stroke::new(2.0, t.hand);
    v.text_cursor.stroke = Stroke::new(1.5, t.text);
    let look = |stroke: Stroke| WidgetVisuals {
        bg_fill: t.raised,
        weak_bg_fill: t.raised,
        bg_stroke: stroke,
        corner_radius: CornerRadius::same(6),
        fg_stroke: Stroke::new(1.0, t.text),
        expansion: 0.0,
    };
    v.widgets.noninteractive = look(Stroke::new(1.0, t.line));
    v.widgets.inactive = look(Stroke::new(1.0, t.edge));
    v.widgets.hovered = look(Stroke::new(1.0, t.text));
    v.widgets.active = look(Stroke::new(2.0, t.hand));
    v.widgets.open = v.widgets.active;
}
