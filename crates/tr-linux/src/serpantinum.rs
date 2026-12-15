//! Live-sync theme & Hyprland opacity reader/watcher for `~/.config/serpantinum/settings.json`.

use std::path::PathBuf;

use notify::{RecursiveMode, Watcher};
use tr_core::SerpantinumTheme;

pub fn serpantinum_settings_path() -> Option<PathBuf> {
    dirs::config_dir().map(|c| c.join("serpantinum/settings.json"))
}

fn parse_hex(s: &str) -> Option<u32> {
    let trimmed = s.trim().trim_start_matches('#');
    if trimmed.len() == 6 {
        u32::from_str_radix(trimmed, 16).ok()
    } else if trimmed.len() == 8 {
        u32::from_str_radix(&trimmed[..6], 16).ok()
    } else {
        None
    }
}

pub fn read_serpantinum_theme() -> Option<SerpantinumTheme> {
    let path = serpantinum_settings_path()?;
    let raw = std::fs::read_to_string(path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let theme = val.get("theme")?;
    let colors = theme.get("colors")?;

    let hex = |key: &str, fallback: u32| -> u32 {
        colors
            .get(key)
            .and_then(|v| v.as_str())
            .and_then(parse_hex)
            .unwrap_or(fallback)
    };

    let mode = theme.get("mode").and_then(|v| v.as_str()).unwrap_or("dark");
    let dark = !mode.eq_ignore_ascii_case("light");
    let preset = theme
        .get("activePreset")
        .and_then(|v| v.as_str())
        .unwrap_or("Serpantinum")
        .to_string();
    let window_opacity = theme
        .get("windowOpacity")
        .and_then(|v| v.as_u64())
        .unwrap_or(94)
        .clamp(30, 100) as u8;
    let element_opacity = theme
        .get("elementOpacity")
        .and_then(|v| v.as_u64())
        .unwrap_or(90)
        .clamp(30, 100) as u8;
    let border_radius = theme
        .get("borderRadius")
        .and_then(|v| v.as_u64())
        .unwrap_or(10)
        .clamp(0, 24) as u8;
    let font_family = theme
        .get("fontFamily")
        .and_then(|v| v.as_str())
        .unwrap_or("JetBrains Mono")
        .to_string();

    let mauve = hex("mauve", 0xCBA6F7);
    let teal = hex("teal", 0x94E2D5);
    let sapphire = hex("sapphire", 0x74C7EC);
    let blue = hex("blue", 0x89B4FA);

    Some(SerpantinumTheme {
        preset,
        dark,
        window_opacity,
        element_opacity,
        border_radius,
        font_family,
        base: hex("base", if dark { 0x1E1E2E } else { 0xEFF1F5 }),
        mantle: hex("mantle", if dark { 0x181825 } else { 0xE6E9EF }),
        crust: hex("crust", if dark { 0x11111B } else { 0xDCE0E8 }),
        surface0: hex("surface0", if dark { 0x313244 } else { 0xCCD0DA }),
        surface1: hex("surface1", if dark { 0x45475A } else { 0xBCC0CC }),
        surface2: hex("surface2", if dark { 0x585B70 } else { 0xACB0BE }),
        overlay0: hex("overlay0", 0x6C7086),
        overlay1: hex("overlay1", 0x7F849C),
        text: hex("text", if dark { 0xCDD6F4 } else { 0x4C4F69 }),
        subtext0: hex("subtext0", if dark { 0xA6ADC8 } else { 0x6C6F85 }),
        subtext1: hex("subtext1", if dark { 0xBAC2DE } else { 0x5C5F77 }),
        accent: mauve,
        mauve,
        sapphire,
        teal,
        blue,
        green: hex("green", 0xA6E3A1),
        yellow: hex("yellow", 0xF9E2AF),
        peach: hex("peach", 0xFAB387),
        red: hex("red", 0xF38BA8),
    })
}

pub struct SerpantinumWatch {
    _watcher: notify::RecommendedWatcher,
}

pub fn watch_serpantinum_theme<F>(on_change: F) -> Option<SerpantinumWatch>
where
    F: Fn(SerpantinumTheme) + Send + Sync + 'static,
{
    let settings_path = serpantinum_settings_path()?;
    let parent = settings_path.parent()?.to_path_buf();
    if !parent.exists() {
        return None;
    }

    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(ev) = res {
            let touches = ev
                .paths
                .iter()
                .any(|p| p.file_name().is_some_and(|n| n == "settings.json"));
            if touches {
                if let Some(theme) = read_serpantinum_theme() {
                    on_change(theme);
                }
            }
        }
    })
    .ok()?;

    watcher.watch(&parent, RecursiveMode::NonRecursive).ok()?;
    Some(SerpantinumWatch { _watcher: watcher })
}
