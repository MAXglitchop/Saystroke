//! Offline-bundled official/open-source AI provider brand logos (`96×96` PNGs)
//! styled on high-contrast brand-colored rounded tiles.
//!
//! Marks sourced from `@lobehub/icons-static-png` (MIT), `simple-icons` (CC0, Deepgram),
//! and official public favicons (`cartesia.ai`, `sarvam.ai`). Zero runtime network fetches
//! and zero assets copied from Spokenly.

use eframe::egui::{
    self, Align2, Color32, ColorImage, CornerRadius, FontId, Pos2, Rect, Stroke, StrokeKind,
    TextureHandle, TextureOptions,
};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

struct TileStyle {
    bg: Color32,
    border_on_dark: bool,
    border_on_light: bool,
    pad_frac: f32,
}

fn tile_style(id: &str, is_dark: bool) -> TileStyle {
    match id {
        "groq" => TileStyle {
            bg: Color32::from_rgb(0xf5, 0x50, 0x36),
            border_on_dark: false,
            border_on_light: false,
            pad_frac: 0.17,
        },
        "openai" => TileStyle {
            bg: Color32::from_rgb(0x11, 0x11, 0x13),
            border_on_dark: true,
            border_on_light: false,
            pad_frac: 0.17,
        },
        "elevenlabs" => TileStyle {
            bg: Color32::WHITE,
            border_on_dark: false,
            border_on_light: true,
            pad_frac: 0.21,
        },
        "openrouter" => TileStyle {
            bg: Color32::from_rgb(0x6b, 0x4e, 0xff),
            border_on_dark: false,
            border_on_light: false,
            pad_frac: 0.18,
        },
        "vercel_ai_gateway" => TileStyle {
            bg: Color32::WHITE,
            border_on_dark: false,
            border_on_light: true,
            pad_frac: 0.22,
        },
        "gemini" => TileStyle {
            bg: Color32::WHITE,
            border_on_dark: false,
            border_on_light: true,
            pad_frac: 0.16,
        },
        "deepgram" => TileStyle {
            bg: Color32::from_rgb(0x11, 0x11, 0x13),
            border_on_dark: true,
            border_on_light: false,
            pad_frac: 0.20,
        },
        "mistral" => TileStyle {
            bg: Color32::from_rgb(0xff, 0x82, 0x05),
            border_on_dark: false,
            border_on_light: false,
            pad_frac: 0.17,
        },
        "assemblyai" => TileStyle {
            bg: Color32::from_rgb(0x25, 0x63, 0xeb),
            border_on_dark: false,
            border_on_light: false,
            pad_frac: 0.19,
        },
        "microsoft_foundry" => TileStyle {
            bg: Color32::WHITE,
            border_on_dark: false,
            border_on_light: true,
            pad_frac: 0.19,
        },
        "cartesia" => TileStyle {
            bg: Color32::from_rgb(0x30, 0x9d, 0x4b),
            border_on_dark: false,
            border_on_light: false,
            pad_frac: 0.10,
        },
        "cohere" => TileStyle {
            bg: Color32::WHITE,
            border_on_dark: false,
            border_on_light: true,
            pad_frac: 0.16,
        },
        "fireworks" => TileStyle {
            bg: Color32::from_rgb(0x6d, 0x28, 0xd9),
            border_on_dark: false,
            border_on_light: false,
            pad_frac: 0.16,
        },
        "sarvam" => TileStyle {
            bg: Color32::WHITE,
            border_on_dark: false,
            border_on_light: true,
            pad_frac: 0.12,
        },
        "straico" => TileStyle {
            bg: Color32::from_rgb(0x5b, 0x5c, 0xe6),
            border_on_dark: false,
            border_on_light: false,
            pad_frac: 0.18,
        },
        "alibaba" => TileStyle {
            bg: Color32::from_rgb(0xff, 0x6a, 0x00),
            border_on_dark: false,
            border_on_light: false,
            pad_frac: 0.15,
        },
        "xai" => TileStyle {
            bg: Color32::from_rgb(0x0b, 0x0b, 0x0d),
            border_on_dark: true,
            border_on_light: false,
            pad_frac: 0.18,
        },
        "anthropic" => TileStyle {
            bg: Color32::from_rgb(0xd9, 0x77, 0x57),
            border_on_dark: false,
            border_on_light: false,
            pad_frac: 0.0,
        },
        "deepseek" => TileStyle {
            bg: Color32::from_rgb(0x4d, 0x6b, 0xfe),
            border_on_dark: false,
            border_on_light: false,
            pad_frac: 0.0,
        },
        "cerebras" => TileStyle {
            bg: Color32::from_rgb(0xf1, 0x5a, 0x24),
            border_on_dark: false,
            border_on_light: false,
            pad_frac: 0.0,
        },
        "zai" => TileStyle {
            bg: Color32::from_rgb(0x18, 0x18, 0x1b),
            border_on_dark: true,
            border_on_light: false,
            pad_frac: 0.0,
        },
        "bedrock_mantle" => TileStyle {
            bg: Color32::from_rgb(0xf5, 0x9e, 0x0b),
            border_on_dark: false,
            border_on_light: false,
            pad_frac: 0.0,
        },
        "apple_intelligence" => TileStyle {
            bg: Color32::from_rgb(0x7c, 0x3a, 0xed),
            border_on_dark: false,
            border_on_light: false,
            pad_frac: 0.0,
        },
        _ => TileStyle {
            bg: if is_dark {
                Color32::from_rgb(0x27, 0x27, 0x2a)
            } else {
                Color32::from_rgb(0x1f, 0x29, 0x37)
            },
            border_on_dark: true,
            border_on_light: false,
            pad_frac: 0.0,
        },
    }
}

fn png_bytes(id: &str) -> Option<&'static [u8]> {
    Some(match id {
        "groq" => include_bytes!("../../resources/provider_icons/groq_dark.png"),
        "openai" => include_bytes!("../../resources/provider_icons/openai_dark.png"),
        "elevenlabs" => include_bytes!("../../resources/provider_icons/elevenlabs_light.png"),
        "openrouter" => include_bytes!("../../resources/provider_icons/openrouter_dark.png"),
        "vercel_ai_gateway" => include_bytes!("../../resources/provider_icons/vercel_ai_gateway_light.png"),
        "gemini" => include_bytes!("../../resources/provider_icons/gemini_light.png"),
        "deepgram" => include_bytes!("../../resources/provider_icons/deepgram_mono_white.png"),
        "mistral" => include_bytes!("../../resources/provider_icons/mistral_mono_white.png"),
        "assemblyai" => include_bytes!("../../resources/provider_icons/assemblyai_mono_white.png"),
        "microsoft_foundry" => include_bytes!("../../resources/provider_icons/microsoft_foundry_color.png"),
        "cartesia" => include_bytes!("../../resources/provider_icons/cartesia_light.png"),
        "cohere" => include_bytes!("../../resources/provider_icons/cohere_light.png"),
        "fireworks" => include_bytes!("../../resources/provider_icons/fireworks_mono_white.png"),
        "sarvam" => include_bytes!("../../resources/provider_icons/sarvam_light.png"),
        "straico" => include_bytes!("../../resources/provider_icons/straico_mono_white.png"),
        "alibaba" => include_bytes!("../../resources/provider_icons/alibaba_mono_white.png"),
        "xai" => include_bytes!("../../resources/provider_icons/xai_dark.png"),
        _ => return None,
    })
}

pub(crate) fn decode_png_rgba(bytes: &[u8]) -> Option<ColorImage> {
    let mut decoder = png::Decoder::new(bytes);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let data = &buf[..info.buffer_size()];
    let w = info.width as usize;
    let h = info.height as usize;
    let rgba = match info.color_type {
        png::ColorType::Rgba => data.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity(w * h * 4);
            for chunk in data.chunks_exact(3) {
                out.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity(w * h * 4);
            for chunk in data.chunks_exact(2) {
                out.extend_from_slice(&[chunk[0], chunk[0], chunk[0], chunk[1]]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity(w * h * 4);
            for &g in data {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        _ => return None,
    };
    Some(ColorImage::from_rgba_unmultiplied([w, h], &rgba))
}

fn texture_for(ctx: &egui::Context, id: &str) -> Option<TextureHandle> {
    static CACHE: OnceLock<Mutex<HashMap<String, TextureHandle>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(handle) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(id) {
        return Some(handle.clone());
    }
    let bytes = png_bytes(id)?;
    let img = decode_png_rgba(bytes)?;
    let handle = ctx.load_texture(format!("provider_tile_{id}"), img, TextureOptions::LINEAR);
    cache
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(id.to_string(), handle.clone());
    Some(handle)
}

/// Paint a crisp bundled provider logo on a brand-colored rounded square tile.
pub fn paint_logo(
    ui: &egui::Ui,
    center: Pos2,
    box_size: f32,
    id: &str,
    is_dark: bool,
    radius: u8,
) {
    let style = tile_style(id, is_dark);
    let rect = Rect::from_center_size(center, egui::vec2(box_size, box_size));
    let cr = CornerRadius::same(radius);
    ui.painter().rect_filled(rect, cr, style.bg);

    if is_dark && style.border_on_dark {
        ui.painter().rect_stroke(
            rect,
            cr,
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 42)),
            StrokeKind::Inside,
        );
    } else if !is_dark && style.border_on_light {
        ui.painter().rect_stroke(
            rect,
            cr,
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 0, 0, 26)),
            StrokeKind::Inside,
        );
    }

    if let Some(tex) = texture_for(ui.ctx(), id) {
        let img_rect = rect.shrink(box_size * style.pad_frac);
        ui.painter().image(
            tex.id(),
            img_rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        // Clean monogram tiles for providers without bundled PNGs and Custom / Localhost.
        let (glyph, fg) = match id {
            "anthropic" => ("A", Color32::WHITE),
            "deepseek" => ("D", Color32::WHITE),
            "cerebras" => ("C", Color32::WHITE),
            "zai" => ("Z", Color32::WHITE),
            "bedrock_mantle" => ("B", Color32::from_rgb(0x11, 0x11, 0x13)),
            "apple_intelligence" => ("AI", Color32::WHITE),
            _ => ("{}", Color32::WHITE),
        };
        let font_scale = if glyph.len() > 1 { 0.40 } else { 0.50 };
        ui.painter().text(
            center + egui::vec2(0.0, -0.5),
            Align2::CENTER_CENTER,
            glyph,
            FontId::monospace((box_size * font_scale).max(9.0)),
            fg,
        );
    }
}
