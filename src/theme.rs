use std::fs;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteMode {
    BlueHour,
    Candlelight,
    Moonlit,
    Omarchy,
}

impl PaletteMode {
    pub const ALL: [PaletteMode; 4] = [
        Self::BlueHour,
        Self::Candlelight,
        Self::Moonlit,
        Self::Omarchy,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::BlueHour => "Blue Hour",
            Self::Candlelight => "Candlelight",
            Self::Moonlit => "Moonlit",
            Self::Omarchy => "Omarchy",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AppPalette {
    pub bg: [f32; 3],
    pub surface: [f32; 3],
    pub text: [f32; 3],
    pub muted: [f32; 3],
    pub rim_cool: [f32; 3],
    pub warm_ember: [f32; 3],
    pub accent: [f32; 3],
}

impl AppPalette {
    pub fn blue_hour() -> Self {
        Self {
            bg: [0.068, 0.054, 0.090],      // Deep velvet plum-obsidian (#110e17)
            surface: [0.110, 0.090, 0.142], // Frosted dark glass
            text: [0.960, 0.935, 0.905],    // Warm alabaster ivory
            muted: [0.640, 0.605, 0.645],
            rim_cool: [0.460, 0.620, 0.890], // Blue-hour window twilight
            warm_ember: [0.970, 0.650, 0.480], // Warm indoor lamp / ember
            accent: [0.870, 0.605, 0.495],   // Terracotta peach accent
        }
    }

    pub fn candlelight() -> Self {
        Self {
            bg: [0.075, 0.048, 0.052], // Deep dark burgundy-mahogany
            surface: [0.130, 0.088, 0.094],
            text: [0.975, 0.930, 0.885],
            muted: [0.690, 0.590, 0.575],
            rim_cool: [0.760, 0.420, 0.480], // Warm rose twilight fill
            warm_ember: [1.000, 0.680, 0.400], // Rich golden candle glow
            accent: [0.920, 0.640, 0.450],
        }
    }

    pub fn moonlit() -> Self {
        Self {
            bg: [0.045, 0.055, 0.082], // Cool midnight slate
            surface: [0.086, 0.104, 0.148],
            text: [0.935, 0.950, 0.980],
            muted: [0.580, 0.630, 0.720],
            rim_cool: [0.580, 0.750, 0.980], // Crisp silver moonlight
            warm_ember: [0.840, 0.740, 0.700], // Soft pearl highlight
            accent: [0.660, 0.785, 0.960],
        }
    }

    pub fn from_omarchy_live() -> Self {
        let mut pal = Self::blue_hour();
        let Some(home) = std::env::var_os("HOME") else {
            return pal;
        };
        let path = PathBuf::from(home).join(".local/state/omarchy/current/theme/colors.toml");
        let Ok(content) = fs::read_to_string(path) else {
            return pal;
        };

        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let Some((k, v)) = trimmed.split_once('=') else {
                continue;
            };
            let key = k.trim();
            let val_with_hash = if let Some(pos) = v.find('#') {
                let after = &v[pos..];
                let end = after
                    .find(|c: char| c == '"' || c == '\'' || c.is_whitespace())
                    .unwrap_or(after.len());
                &after[..end]
            } else {
                v.trim().trim_matches(|c| c == '"' || c == '\'')
            };

            let Some(rgb) = parse_hex_rgb(val_with_hash) else {
                continue;
            };
            match key {
                "darker_background" | "dark_background" | "background" => {
                    if key == "darker_background" || pal.bg == Self::blue_hour().bg {
                        pal.bg = rgb;
                    }
                }
                "lighter_background" => pal.surface = rgb,
                "foreground" => pal.text = rgb,
                "muted" => pal.muted = rgb,
                "accent" => pal.accent = rgb,
                "blue" => pal.rim_cool = rgb,
                "orange" => pal.warm_ember = rgb,
                _ => {}
            }
        }
        pal
    }

    pub fn for_mode(mode: PaletteMode) -> Self {
        match mode {
            PaletteMode::BlueHour => Self::blue_hour(),
            PaletteMode::Candlelight => Self::candlelight(),
            PaletteMode::Moonlit => Self::moonlit(),
            PaletteMode::Omarchy => Self::from_omarchy_live(),
        }
    }

    pub fn bg_linear(&self) -> [f64; 3] {
        let to_lin = |c: f32| -> f64 {
            let v = c.clamp(0.0, 1.0) as f64;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        [to_lin(self.bg[0]), to_lin(self.bg[1]), to_lin(self.bg[2])]
    }
}

pub fn parse_hex_rgb(hex: &str) -> Option<[f32; 3]> {
    let clean = hex
        .trim()
        .trim_matches(|c| c == '"' || c == '\'')
        .trim_start_matches('#');
    if clean.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&clean[0..2], 16).ok()? as f32 / 255.0;
    let g = u8::from_str_radix(&clean[2..4], 16).ok()? as f32 / 255.0;
    let b = u8::from_str_radix(&clean[4..6], 16).ok()? as f32 / 255.0;
    Some([r, g, b])
}

pub fn rgb_to_egui(c: [f32; 3]) -> egui::Color32 {
    egui::Color32::from_rgb(
        (c[0].clamp(0.0, 1.0) * 255.0) as u8,
        (c[1].clamp(0.0, 1.0) * 255.0) as u8,
        (c[2].clamp(0.0, 1.0) * 255.0) as u8,
    )
}
