//! Modern dark SaaS & Apple-inspired material theme system (Monify Obsidian Ember default + Serpantinum sync).

use gpui_kit::{Hsla, Pixels, px, rgb, rgba};
use tr_core::SerpantinumTheme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    ModernObsidian,
    SerpantinumSync,
    CatppuccinMocha,
    TokyoNight,
}

impl ThemeMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::ModernObsidian => "Obsidian",
            Self::SerpantinumSync => "Serpantinum",
            Self::CatppuccinMocha => "Mocha",
            Self::TokyoNight => "Tokyo",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::ModernObsidian => Self::SerpantinumSync,
            Self::SerpantinumSync => Self::CatppuccinMocha,
            Self::CatppuccinMocha => Self::TokyoNight,
            Self::TokyoNight => Self::ModernObsidian,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppTheme {
    pub mode: ThemeMode,
    pub raw: SerpantinumTheme,
}

impl AppTheme {
    pub fn preset(mode: ThemeMode, synced: Option<&SerpantinumTheme>) -> Self {
        let raw = match mode {
            // Monify / Apple Dark inspired: deep obsidian neutrals + bold vermilion-orange data accent
            ThemeMode::ModernObsidian => SerpantinumTheme {
                preset: "Obsidian Ember".to_string(),
                dark: true,
                window_opacity: 96,
                element_opacity: 95,
                border_radius: 14,
                font_family: "Inter".to_string(),
                base: 0x0B0B0F,
                mantle: 0x121217,
                crust: 0x08080B,
                surface0: 0x1A1A22,
                surface1: 0x262630,
                surface2: 0x343442,
                overlay0: 0x52525E,
                overlay1: 0x71717A,
                text: 0xF4F4F5,
                subtext0: 0x8E8E98,
                subtext1: 0xB4B4BE,
                accent: 0xFF4D2E,
                mauve: 0xFF4D2E,
                sapphire: 0xE4E4E7,
                teal: 0x34D399,
                blue: 0x60A5FA,
                green: 0x34D399,
                yellow: 0xFBBF24,
                peach: 0xFB923C,
                red: 0xF87171,
            },
            ThemeMode::SerpantinumSync => synced.cloned().unwrap_or_default(),
            ThemeMode::CatppuccinMocha => SerpantinumTheme::default(),
            ThemeMode::TokyoNight => SerpantinumTheme {
                preset: "Tokyo Night".to_string(),
                dark: true,
                window_opacity: 95,
                element_opacity: 92,
                border_radius: 12,
                font_family: "Inter".to_string(),
                base: 0x14151E,
                mantle: 0x1A1B26,
                crust: 0x0F1017,
                surface0: 0x23273A,
                surface1: 0x323852,
                surface2: 0x414868,
                overlay0: 0x565F89,
                overlay1: 0x737AA2,
                text: 0xD5DCF8,
                subtext0: 0x8F9BC4,
                subtext1: 0xA9B1D6,
                accent: 0x7AA2F7,
                mauve: 0xBB9AF7,
                sapphire: 0x7DCFFF,
                teal: 0x73DACA,
                blue: 0x7AA2F7,
                green: 0x9ECE6A,
                yellow: 0xE0AF68,
                peach: 0xFF9E64,
                red: 0xF7768E,
            },
        };
        Self { mode, raw }
    }

    // Modern radii scale (bento cards, inner wells, pill chips)
    pub fn panel_radius(&self) -> Pixels {
        px(16.0)
    }

    pub fn card_radius(&self) -> Pixels {
        px(12.0)
    }

    pub fn chip_radius(&self) -> Pixels {
        px(8.0)
    }

    pub fn pill_radius(&self) -> Pixels {
        px(999.0)
    }

    pub fn c(&self, hex: u32) -> Hsla {
        rgb(hex).into()
    }

    pub fn ca(&self, hex: u32, alpha: u8) -> Hsla {
        rgba((hex << 8) | (alpha as u32)).into()
    }

    // Layered material surfaces (Apple depth hierarchy)
    pub fn bg_canvas(&self) -> Hsla {
        let alpha = ((self.raw.window_opacity as f32 / 100.0) * 255.0)
            .round()
            .clamp(215.0, 255.0) as u8;
        self.ca(self.raw.base, alpha)
    }

    pub fn bg_sidebar(&self) -> Hsla {
        self.ca(self.raw.crust, 244)
    }

    pub fn bg_card(&self) -> Hsla {
        self.ca(self.raw.mantle, 245)
    }

    pub fn bg_well(&self) -> Hsla {
        self.ca(self.raw.crust, 230)
    }

    pub fn surface0(&self) -> Hsla {
        self.c(self.raw.surface0)
    }

    pub fn surface0_soft(&self) -> Hsla {
        self.ca(self.raw.surface0, 180)
    }

    pub fn surface1(&self) -> Hsla {
        self.c(self.raw.surface1)
    }

    pub fn surface1_soft(&self) -> Hsla {
        self.ca(self.raw.surface1, 190)
    }

    pub fn surface2_dot(&self) -> Hsla {
        self.ca(self.raw.overlay0, 140)
    }

    /// Subtle 1px hairline border (Apple material edge)
    pub fn hairline(&self) -> Hsla {
        rgba(0xFFFFFF12).into()
    }

    /// Brighter top specular rim (light catching top of elevated surfaces)
    pub fn specular_top(&self) -> Hsla {
        rgba(0xFFFFFF1F).into()
    }

    // Optical typography hierarchy
    pub fn text(&self) -> Hsla {
        self.c(self.raw.text)
    }

    pub fn subtext(&self) -> Hsla {
        self.c(self.raw.subtext1)
    }

    pub fn muted(&self) -> Hsla {
        self.c(self.raw.subtext0)
    }

    /// High-contrast label on solid accent buttons/pills
    pub fn on_accent(&self) -> Hsla {
        if self.mode == ThemeMode::ModernObsidian {
            rgb(0xFFFFFF).into()
        } else {
            self.c(self.raw.crust)
        }
    }

    pub fn accent(&self) -> Hsla {
        self.c(self.raw.accent)
    }

    pub fn accent_hex(&self) -> u32 {
        self.raw.accent
    }

    pub fn accent_soft(&self) -> Hsla {
        self.ca(self.raw.accent, 28)
    }

    pub fn secondary_line_hex(&self) -> u32 {
        self.raw.subtext1
    }

    pub fn secondary(&self) -> Hsla {
        self.c(self.raw.subtext1)
    }

    pub fn ok(&self) -> Hsla {
        self.c(self.raw.green)
    }

    pub fn warning(&self) -> Hsla {
        self.c(self.raw.peach)
    }

    pub fn danger(&self) -> Hsla {
        self.c(self.raw.red)
    }

    pub fn heat_hex(&self, pct: f32) -> u32 {
        if pct >= 90.0 {
            self.raw.red
        } else if pct >= 75.0 {
            self.raw.peach
        } else {
            self.raw.accent
        }
    }

    pub fn heat(&self, pct: f32) -> Hsla {
        self.c(self.heat_hex(pct))
    }

    pub fn temp_color(&self, temp_c: f32) -> Hsla {
        if temp_c >= 84.0 {
            self.danger()
        } else if temp_c >= 72.0 {
            self.warning()
        } else {
            self.text()
        }
    }
}
