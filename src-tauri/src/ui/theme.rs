//! Wispr Flow design system tokens, color ramps, embedded SIL OFL 1.1 typography
//! (`Figtree`, `EBGaramond`, `JetBrainsMono`), and `egui` theme setup.
//!
//! Hex values match `@wispr/tokens` from Wispr Flow 1.6.1959. Fonts are bundled
//! directly from Google Fonts' official SIL OFL 1.1 repositories.

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Shadow, Stroke, Visuals};

// === Raw Brand Palette Constants (exact @wispr/tokens hex values) ===
pub const SAND_50: Color32 = Color32::from_rgb(0xfc, 0xfc, 0xfb);
pub const SAND_100: Color32 = Color32::from_rgb(0xfa, 0xf9, 0xf7);
pub const SAND_200: Color32 = Color32::from_rgb(0xf8, 0xf7, 0xf3);
pub const SAND_300: Color32 = Color32::from_rgb(0xf7, 0xf6, 0xf2);
pub const SAND_400: Color32 = Color32::from_rgb(0xf6, 0xf5, 0xf1);
pub const SAND_500: Color32 = Color32::from_rgb(0xf5, 0xf4, 0xf0);
pub const SAND_600: Color32 = Color32::from_rgb(0xee, 0xeb, 0xe3);
pub const SAND_700: Color32 = Color32::from_rgb(0xc5, 0xc0, 0xb3);
pub const SAND_800: Color32 = Color32::from_rgb(0xa3, 0x9d, 0x8e);
pub const SAND_900: Color32 = Color32::from_rgb(0x73, 0x6e, 0x62);
pub const SAND_950: Color32 = Color32::from_rgb(0x4d, 0x4a, 0x42);

pub const VAST_50: Color32 = Color32::from_rgb(0xe9, 0xe8, 0xe1);
pub const VAST_100: Color32 = Color32::from_rgb(0xde, 0xdd, 0xd7);
pub const VAST_200: Color32 = Color32::from_rgb(0xc8, 0xc8, 0xc2);
pub const VAST_300: Color32 = Color32::from_rgb(0xb3, 0xb2, 0xad);
pub const VAST_400: Color32 = Color32::from_rgb(0x9d, 0x9c, 0x98);
pub const VAST_500: Color32 = Color32::from_rgb(0x87, 0x86, 0x83);
pub const VAST_600: Color32 = Color32::from_rgb(0x71, 0x71, 0x6e);
pub const VAST_700: Color32 = Color32::from_rgb(0x5b, 0x5b, 0x59);
pub const VAST_800: Color32 = Color32::from_rgb(0x46, 0x45, 0x44);
pub const VAST_875: Color32 = Color32::from_rgb(0x34, 0x34, 0x32);
pub const VAST_900: Color32 = Color32::from_rgb(0x30, 0x30, 0x2f);
pub const VAST_910: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x29);
pub const VAST_925: Color32 = Color32::from_rgb(0x20, 0x20, 0x20);
pub const VAST_950: Color32 = Color32::from_rgb(0x1a, 0x1a, 0x1a);

pub const PURE_WHITE: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
pub const PURE_BLACK: Color32 = Color32::from_rgb(0x00, 0x00, 0x00);

pub const DAWN_100: Color32 = Color32::from_rgb(0xfc, 0xf7, 0xff);
pub const DAWN_300: Color32 = Color32::from_rgb(0xf7, 0xeb, 0xff);
pub const DAWN_400: Color32 = Color32::from_rgb(0xf4, 0xe1, 0xff);
pub const DAWN_500: Color32 = Color32::from_rgb(0xf0, 0xd7, 0xff);
pub const DAWN_600: Color32 = Color32::from_rgb(0xd2, 0xac, 0xe9);
pub const DAWN_700: Color32 = Color32::from_rgb(0xa2, 0x6e, 0xc1);
pub const DAWN_800: Color32 = Color32::from_rgb(0x6c, 0x35, 0x8c);
pub const DAWN_900: Color32 = Color32::from_rgb(0x50, 0x2b, 0x66);
pub const DAWN_950: Color32 = Color32::from_rgb(0x3c, 0x29, 0x47);

pub const SIGNAL_500: Color32 = Color32::from_rgb(0xff, 0xbc, 0xf2);
pub const SIGNAL_600: Color32 = Color32::from_rgb(0xe7, 0x8b, 0xd5);

pub const LUMEN_400: Color32 = Color32::from_rgb(0xff, 0xff, 0xeb);
pub const LUMEN_500: Color32 = Color32::from_rgb(0xf7, 0xf7, 0xdb);

pub const FATHOM_50: Color32 = Color32::from_rgb(0xe2, 0xf5, 0xf2);
pub const FATHOM_100: Color32 = Color32::from_rgb(0xd1, 0xf2, 0xee);
pub const FATHOM_200: Color32 = Color32::from_rgb(0xb8, 0xe4, 0xdc);
pub const FATHOM_300: Color32 = Color32::from_rgb(0x9f, 0xd9, 0xcf);
pub const FATHOM_400: Color32 = Color32::from_rgb(0x84, 0xcd, 0xc1);
pub const FATHOM_500: Color32 = Color32::from_rgb(0x68, 0xbd, 0xb0);
pub const FATHOM_600: Color32 = Color32::from_rgb(0x4d, 0xaa, 0x9d);
pub const FATHOM_700: Color32 = Color32::from_rgb(0x36, 0x94, 0x89);
pub const FATHOM_800: Color32 = Color32::from_rgb(0x24, 0x78, 0x72);
pub const FATHOM_DARK_BG: Color32 = Color32::from_rgb(0x29, 0x50, 0x4b);
pub const FATHOM_950: Color32 = Color32::from_rgb(0x03, 0x4f, 0x46);

pub const FLARE_400: Color32 = Color32::from_rgb(0xff, 0x6c, 0x4c);
pub const FLARE_600: Color32 = Color32::from_rgb(0xa6, 0x28, 0x0b);

pub const GLOW_300: Color32 = Color32::from_rgb(0xff, 0xa9, 0x46);
pub const GLOW_500: Color32 = Color32::from_rgb(0xaf, 0x6a, 0x06);

pub const CHORD_500: Color32 = Color32::from_rgb(0x96, 0x5a, 0xce);
pub const CHORD_600: Color32 = Color32::from_rgb(0x72, 0x32, 0xa6);

pub const RED_450: Color32 = Color32::from_rgb(0xff, 0x57, 0x57);
pub const RED_600: Color32 = Color32::from_rgb(0xdc, 0x26, 0x26);
pub const RED_100: Color32 = Color32::from_rgb(0xfe, 0xe2, 0xe2);

pub const GREEN_100: Color32 = Color32::from_rgb(0xd1, 0xfa, 0xe5);
pub const GREEN_400: Color32 = Color32::from_rgb(0x34, 0xd3, 0x99);
pub const GREEN_600: Color32 = Color32::from_rgb(0x05, 0x96, 0x69);

pub const ORANGE_100: Color32 = Color32::from_rgb(0xff, 0xed, 0xd5);
pub const ORANGE_500: Color32 = Color32::from_rgb(0xf9, 0x73, 0x16);
pub const ORANGE_600: Color32 = Color32::from_rgb(0xea, 0x58, 0x0c);

pub const BLUE_100: Color32 = Color32::from_rgb(0xdb, 0xea, 0xfe);
pub const BLUE_400: Color32 = Color32::from_rgb(0x60, 0xa5, 0xfa);
pub const BLUE_600: Color32 = Color32::from_rgb(0x25, 0x63, 0xeb);

/// Exact 6-stop rainbow ring conic gradient from `FlowBar.module.scss`.
pub const RAINBOW_STOPS: [Color32; 6] = [
    DAWN_500,   // #f0d7ff
    SIGNAL_500, // #ffbcf2
    FLARE_400,  // #ff6c4c
    GLOW_300,   // #ffa946
    CHORD_600,  // #7232a6
    DAWN_500,   // #f0d7ff
];

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub is_dark: bool,
    pub background: Color32,
    pub background_secondary: Color32,
    pub background_secondary_hover: Color32,
    pub background_tertiary: Color32,
    pub card: Color32,
    pub popover: Color32,
    pub primary: Color32,
    pub primary_foreground: Color32,
    pub foreground: Color32,
    pub foreground_secondary: Color32,
    pub foreground_tertiary: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub muted_hover: Color32,
    pub row_selected_bg: Color32,
    pub destructive: Color32,
    pub destructive_bg: Color32,
    pub success: Color32,
    pub success_bg: Color32,
    pub warning: Color32,
    pub warning_bg: Color32,
    pub info: Color32,
    pub info_bg: Color32,
    pub upgrade_fg: Color32,
    pub upgrade_bg: Color32,
    pub upgrade_hover: Color32,
    pub emboss_stroke: Color32,
    pub emboss_dawn_stroke: Color32,
    pub diff_add_bg: Color32,
    pub diff_add_fg: Color32,
    pub diff_remove_bg: Color32,
    pub diff_remove_fg: Color32,
    pub sidebar_item_active: Color32,
    pub sidebar_section_title: Color32,
    pub shadow_color: Color32,
    pub hero_card_bg: Color32,
    pub hero_card_fg: Color32,
    pub hero_card_muted: Color32,
    pub hero_card_subtle: Color32,
    pub fathom_scale: [Color32; 5],
}

impl Palette {
    pub fn light() -> Self {
        Self {
            is_dark: false,
            background: Color32::from_rgb(0xf3, 0xed, 0xe1),           // warm editorial cream canvas
            background_secondary: Color32::from_rgb(0xe2, 0xd9, 0xc7), // soft oat control fill
            background_secondary_hover: Color32::from_rgb(0xd8, 0xce, 0xba),
            background_tertiary: Color32::from_rgb(0xea, 0xe1, 0xd1),  // deeper warm cream sidebar/chrome
            card: Color32::from_rgb(0xfa, 0xf5, 0xea),                 // warm ivory lifted card (no stark white)
            popover: Color32::from_rgb(0xfa, 0xf5, 0xea),
            primary: Color32::from_rgb(0x23, 0x1e, 0x18),              // warm espresso ink
            primary_foreground: Color32::from_rgb(0xfa, 0xf5, 0xea),
            foreground: Color32::from_rgb(0x23, 0x1e, 0x18),
            foreground_secondary: Color32::from_rgb(0x2b, 0x25, 0x1e),
            foreground_tertiary: Color32::from_rgb(0x63, 0x5a, 0x4e),  // warm muted stone
            border: Color32::from_rgb(0xdc, 0xd1, 0xbd),               // crisp soft warm-taupe hairline
            border_strong: Color32::from_rgb(0xc2, 0xb5, 0x9e),
            muted_hover: Color32::from_rgb(0xec, 0xe4, 0xd5),
            row_selected_bg: Color32::from_rgba_unmultiplied(0xe9, 0xd7, 0xf6, 150),
            destructive: RED_600,
            destructive_bg: RED_100,
            success: GREEN_600,
            success_bg: GREEN_100,
            warning: ORANGE_600,
            warning_bg: ORANGE_100,
            info: BLUE_600,
            info_bg: BLUE_100,
            upgrade_fg: CHORD_600,
            upgrade_bg: DAWN_400,
            upgrade_hover: DAWN_500,
            emboss_stroke: Color32::from_rgb(0x28, 0x26, 0x24),
            emboss_dawn_stroke: Color32::from_rgb(0x26, 0x22, 0x2c),
            diff_add_bg: FATHOM_100,
            diff_add_fg: FATHOM_950,
            diff_remove_bg: Color32::from_rgba_unmultiplied(0xeb, 0xe9, 0xec, 90),
            diff_remove_fg: SAND_900,
            sidebar_item_active: Color32::from_rgb(0xdf, 0xd4, 0xbf),
            sidebar_section_title: Color32::from_rgb(0x6e, 0x63, 0x55),
            shadow_color: Color32::from_rgba_unmultiplied(35, 28, 18, 16),
            hero_card_bg: VAST_950,
            hero_card_fg: PURE_WHITE,
            hero_card_muted: Color32::from_rgba_unmultiplied(255, 255, 255, 168),
            hero_card_subtle: Color32::from_rgba_unmultiplied(255, 255, 255, 38),
            fathom_scale: [Color32::from_rgb(0xe3, 0xda, 0xc8), FATHOM_100, FATHOM_300, FATHOM_600, FATHOM_950],
        }
    }

    pub fn dark() -> Self {
        Self {
            is_dark: true,
            background: Color32::from_rgb(0x1e, 0x1c, 0x19),           // warm obsidian canvas (mid step)
            background_secondary: Color32::from_rgb(0x30, 0x2c, 0x27), // warm lifted control fill
            background_secondary_hover: Color32::from_rgb(0x39, 0x34, 0x2e),
            background_tertiary: Color32::from_rgb(0x16, 0x15, 0x13),  // deepest warm charcoal sidebar/chrome
            card: Color32::from_rgb(0x27, 0x24, 0x20),                 // lifted warm charcoal card (top step)
            popover: Color32::from_rgb(0x2a, 0x26, 0x22),
            primary: Color32::from_rgb(0xf0, 0xeb, 0xe1),              // warm alabaster ink
            primary_foreground: Color32::from_rgb(0x18, 0x16, 0x14),
            foreground: Color32::from_rgb(0xf0, 0xeb, 0xe1),
            foreground_secondary: Color32::from_rgb(0xe2, 0xdc, 0xd1),
            foreground_tertiary: Color32::from_rgb(0xa3, 0x9a, 0x8d),
            border: Color32::from_rgb(0x36, 0x32, 0x2c),               // crisp warm-taupe hairline
            border_strong: Color32::from_rgb(0x4a, 0x44, 0x3c),
            muted_hover: Color32::from_rgb(0x2d, 0x2a, 0x25),
            row_selected_bg: Color32::from_rgba_unmultiplied(0x6c, 0x35, 0x8c, 70),
            destructive: RED_450,
            destructive_bg: Color32::from_rgba_unmultiplied(0xdc, 0x26, 0x26, 40),
            success: GREEN_400,
            success_bg: Color32::from_rgba_unmultiplied(0x34, 0xd3, 0x99, 40),
            warning: ORANGE_500,
            warning_bg: Color32::from_rgba_unmultiplied(0xf9, 0x73, 0x16, 40),
            info: BLUE_400,
            info_bg: Color32::from_rgba_unmultiplied(0x3b, 0x82, 0xf6, 48),
            upgrade_fg: DAWN_600,
            upgrade_bg: DAWN_950,
            upgrade_hover: DAWN_900,
            emboss_stroke: GLOW_500,
            emboss_dawn_stroke: DAWN_700,
            diff_add_bg: FATHOM_DARK_BG,
            diff_add_fg: FATHOM_100,
            diff_remove_bg: Color32::from_rgb(0x2c, 0x28, 0x24),
            diff_remove_fg: Color32::from_rgb(0x9a, 0x91, 0x84),
            sidebar_item_active: Color32::from_rgb(0x2a, 0x26, 0x22),
            sidebar_section_title: Color32::from_rgb(0x96, 0x8d, 0x80),
            shadow_color: Color32::from_rgba_unmultiplied(0, 0, 0, 115),
            hero_card_bg: Color32::from_rgb(0x27, 0x24, 0x20),
            hero_card_fg: PURE_WHITE,
            hero_card_muted: Color32::from_rgba_unmultiplied(255, 255, 255, 168),
            hero_card_subtle: Color32::from_rgba_unmultiplied(255, 255, 255, 38),
            fathom_scale: [Color32::from_rgb(0x35, 0x30, 0x2a), FATHOM_DARK_BG, FATHOM_700, FATHOM_500, FATHOM_200],
        }
    }

    pub fn from_theme_setting(theme: crate::settings::Theme, system_dark: bool) -> Self {
        match theme {
            crate::settings::Theme::Light => Self::light(),
            crate::settings::Theme::Dark => Self::dark(),
            crate::settings::Theme::System => {
                if system_dark {
                    Self::dark()
                } else {
                    Self::light()
                }
            }
        }
    }

    pub fn card_shadow(&self) -> Shadow {
        Shadow {
            offset: [0, 2],
            blur: if self.is_dark { 10 } else { 8 },
            spread: 0,
            color: self.shadow_color,
        }
    }

    pub fn popover_shadow(&self) -> Shadow {
        Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(0, 0, 0, if self.is_dark { 130 } else { 36 }),
        }
    }
}

pub fn mix_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| -> u8 { ((x as f32) * (1.0 - t) + (y as f32) * t).round() as u8 };
    Color32::from_rgba_unmultiplied(
        lerp(a.r(), b.r()),
        lerp(a.g(), b.g()),
        lerp(a.b(), b.b()),
        lerp(a.a(), b.a()),
    )
}

pub fn serif_family() -> FontFamily {
    FontFamily::Name("wispr-serif".into())
}

/// Embed open-source SIL OFL 1.1 fonts directly in the Rust binary:
/// `Figtree`, `Figtree-Italic`, `EBGaramond`, and `JetBrainsMono`.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(
        "figtree".into(),
        FontData::from_static(include_bytes!("../../resources/fonts/Figtree.ttf")).into(),
    );
    fonts.font_data.insert(
        "figtree-italic".into(),
        FontData::from_static(include_bytes!("../../resources/fonts/Figtree-Italic.ttf")).into(),
    );
    fonts.font_data.insert(
        "eb-garamond".into(),
        FontData::from_static(include_bytes!("../../resources/fonts/EBGaramond.ttf")).into(),
    );
    fonts.font_data.insert(
        "jetbrains-mono".into(),
        FontData::from_static(include_bytes!("../../resources/fonts/JetBrainsMono.ttf")).into(),
    );

    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "figtree".into());

    fonts
        .families
        .insert(serif_family(), vec!["eb-garamond".into(), "figtree".into()]);

    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "jetbrains-mono".into());

    ctx.set_fonts(fonts);
}

pub fn apply_theme(ctx: &egui::Context, p: &Palette) {
    let mut visuals = if p.is_dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.panel_fill = p.background;
    visuals.window_fill = p.card;
    visuals.extreme_bg_color = p.card;
    visuals.faint_bg_color = p.background_tertiary;
    visuals.code_bg_color = p.background_secondary;
    visuals.override_text_color = Some(p.foreground);

    visuals.selection.bg_fill = p.row_selected_bg;
    visuals.selection.stroke = Stroke::new(1.0, if p.is_dark { DAWN_600 } else { DAWN_800 });

    visuals.hyperlink_color = if p.is_dark { DAWN_600 } else { CHORD_600 };
    visuals.warn_fg_color = p.warning;
    visuals.error_fg_color = p.destructive;

    visuals.widgets.noninteractive.bg_fill = p.background_tertiary;
    visuals.widgets.noninteractive.weak_bg_fill = p.background_tertiary;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.foreground);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = p.card;
    visuals.widgets.inactive.weak_bg_fill = p.background_secondary;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border_strong);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, p.foreground);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);

    visuals.widgets.hovered.bg_fill = p.background_tertiary;
    visuals.widgets.hovered.weak_bg_fill = p.background_secondary_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.2, p.foreground_tertiary);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, p.foreground);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);

    visuals.widgets.active.bg_fill = p.background_secondary;
    visuals.widgets.active.weak_bg_fill = p.background_secondary_hover;
    visuals.widgets.active.bg_stroke = Stroke::new(1.5, p.primary);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, p.foreground);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);

    visuals.widgets.open.bg_fill = p.popover;
    visuals.widgets.open.bg_stroke = Stroke::new(1.5, p.primary);
    visuals.widgets.open.corner_radius = CornerRadius::same(8);

    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.window_stroke = Stroke::new(1.0, p.border);
    visuals.popup_shadow = p.popover_shadow();

    ctx.set_visuals(visuals);

    ctx.style_mut(|style| {
        style.animation_time = 0.14;
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 7.0);
        style.spacing.interact_size = egui::vec2(40.0, 32.0);
        style.spacing.slider_width = 160.0;
        style.spacing.scroll.floating = true;
        style.spacing.scroll.bar_width = 5.0;
        style.spacing.scroll.bar_inner_margin = 2.0;
        style.spacing.scroll.dormant_background_opacity = 0.0;
        style.spacing.scroll.dormant_handle_opacity = 0.22;
        style.spacing.scroll.active_handle_opacity = 0.55;
        style.visuals.window_shadow = p.card_shadow();
    });
}
