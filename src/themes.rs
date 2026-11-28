use anyhow::{Result, bail};
use serde_json::{Value, json};

use crate::db::Database;
use crate::models::StoredTheme;

/// Validate and sanitize an imported `.cagetheme` JSON bundle so only declarative settings
/// and safe data-URI / local image assets are permitted (zero executable code).
pub fn validate_cagetheme_bundle(raw: &Value) -> Result<(String, String, Value)> {
    let obj = raw
        .as_object()
        .ok_or_else(|| anyhow::anyhow!(".cagetheme must be a JSON object"))?;

    let format = obj
        .get("format")
        .and_then(|v| v.as_str())
        .unwrap_or("cage-theme-v1");
    if format != "cage-theme-v1" {
        bail!("unsupported .cagetheme format: {format}");
    }

    let config = obj.get("config").unwrap_or(raw);
    let cfg_obj = config
        .as_object()
        .ok_or_else(|| anyhow::anyhow!("theme config must be a JSON object"))?;

    let id = cfg_obj
        .get("id")
        .and_then(|v| v.as_str())
        .or_else(|| obj.get("id").and_then(|v| v.as_str()))
        .unwrap_or("custom-theme")
        .trim()
        .to_string();
    let name = cfg_obj
        .get("name")
        .and_then(|v| v.as_str())
        .or_else(|| obj.get("name").and_then(|v| v.as_str()))
        .unwrap_or("Custom Theme")
        .trim()
        .to_string();

    if id.is_empty() || name.is_empty() {
        bail!("theme id and name cannot be empty");
    }

    // Reject script payloads or SVG/HTML injection inside image asset fields.
    for asset_key in ["bgImage", "mascotMediaUrl", "customIconUrl"] {
        if let Some(val) = cfg_obj.get(asset_key).and_then(|v| v.as_str()) {
            let trimmed = val.trim();
            if trimmed.is_empty() {
                continue;
            }
            let low = trimmed.to_ascii_lowercase();
            let allowed_data = low.starts_with("data:image/png;")
                || low.starts_with("data:image/jpeg;")
                || low.starts_with("data:image/webp;")
                || low.starts_with("data:image/gif;")
                || low.starts_with("data:image/apng;");
            if !allowed_data {
                bail!("unsafe or unsupported asset URI in {asset_key} (allowed: PNG, JPEG, WebP, GIF, APNG data URIs)");
            }
            if trimmed.len() > 6 * 1024 * 1024 {
                bail!("asset {asset_key} exceeds 6MB declarative limit");
            }
        }
    }

    Ok((id, name, config.clone()))
}

/// Built-in 8 visual themes: Dark and Light variants for each of the 4 theme families.
pub fn builtin_themes() -> Vec<StoredTheme> {
    let now = Database::now_iso();
    vec![
        // 1A. NEON CYBERPUNK (DARK)
        StoredTheme {
            id: "neon".to_string(),
            name: "NEON CYBERPUNK · Dark".to_string(),
            builtin: true,
            config: json!({
                "id": "neon",
                "family": "neon",
                "name": "NEON CYBERPUNK · Dark",
                "mode": "dark",
                "palette": {
                    "bg": "#07090D",
                    "surface": "#10141C",
                    "surfaceAlt": "#0C1018",
                    "text": "#F1F4F8",
                    "muted": "#8A98B2",
                    "border": "#1E2D45",
                    "primary": "#00E5FF",
                    "secondary": "#FF39D4",
                    "accent": "#39FF88",
                    "warning": "#FFB800",
                    "danger": "#FF4567"
                },
                "typography": {
                    "fontFamily": "'Space Grotesk', 'Inter', system-ui, sans-serif",
                    "monoFamily": "'JetBrains Mono', ui-monospace, monospace",
                    "baseSizePx": 13
                },
                "shape": {
                    "radiusPx": 8,
                    "borderWidthPx": 1,
                    "buttonShape": "chamfer",
                    "windowStyle": "cyber",
                    "density": "comfortable"
                },
                "effects": {
                    "glowIntensity": 68,
                    "panelOpacity": 92,
                    "blurPx": 10,
                    "decorationsEnabled": true,
                    "backgroundEffect": 60,
                    "texture": "grid"
                },
                "chartStyle": "neon",
                "iconPack": "cyber",
                "mascot": {
                    "theme": "neon",
                    "cage": "hex",
                    "head": "cloud",
                    "faceStyle": "terminal",
                    "barCount": 6,
                    "glow": 70,
                    "texture": false,
                    "bg": "#080b16",
                    "ink": "#e9faff",
                    "shell": "#6c94ff",
                    "shade": "#343caa",
                    "face": "#101b37",
                    "eye": "#74faff",
                    "metal": "#6cecff",
                    "accent": "#f54fe4"
                }
            }),
            updated_at: now.clone(),
        },
        // 1B. NEON CYBERPUNK (LIGHT)
        StoredTheme {
            id: "neon-light".to_string(),
            name: "NEON CYBERPUNK · Light".to_string(),
            builtin: true,
            config: json!({
                "id": "neon-light",
                "family": "neon",
                "name": "NEON CYBERPUNK · Light",
                "mode": "light",
                "palette": {
                    "bg": "#EDF4FA",
                    "surface": "#FFFFFF",
                    "surfaceAlt": "#E3ECF7",
                    "text": "#0B1626",
                    "muted": "#506480",
                    "border": "#A5C4E0",
                    "primary": "#0087B3",
                    "secondary": "#C61CA0",
                    "accent": "#0B9E4B",
                    "warning": "#C27A00",
                    "danger": "#D9264B"
                },
                "typography": {
                    "fontFamily": "'Space Grotesk', 'Inter', system-ui, sans-serif",
                    "monoFamily": "'JetBrains Mono', ui-monospace, monospace",
                    "baseSizePx": 13
                },
                "shape": {
                    "radiusPx": 8,
                    "borderWidthPx": 1,
                    "buttonShape": "chamfer",
                    "windowStyle": "cyber",
                    "density": "comfortable"
                },
                "effects": {
                    "glowIntensity": 25,
                    "panelOpacity": 96,
                    "blurPx": 6,
                    "decorationsEnabled": true,
                    "backgroundEffect": 45,
                    "texture": "grid"
                },
                "chartStyle": "neon",
                "iconPack": "cyber",
                "mascot": {
                    "theme": "neon",
                    "cage": "hex",
                    "head": "cloud",
                    "faceStyle": "terminal",
                    "barCount": 6,
                    "glow": 15,
                    "texture": false,
                    "bg": "#edf4fa",
                    "ink": "#0c1c36",
                    "shell": "#4b79ff",
                    "shade": "#2a47b5",
                    "face": "#0f2042",
                    "eye": "#6ff9ff",
                    "metal": "#0087b3",
                    "accent": "#c61ca0"
                }
            }),
            updated_at: now.clone(),
        },
        // 2A. PURE / APPLE MINIMAL (LIGHT)
        StoredTheme {
            id: "pure".to_string(),
            name: "PURE MINIMAL · Light".to_string(),
            builtin: true,
            config: json!({
                "id": "pure",
                "family": "pure",
                "name": "PURE MINIMAL · Light",
                "mode": "light",
                "palette": {
                    "bg": "#FAFAFA",
                    "surface": "#FFFFFF",
                    "surfaceAlt": "#F4F5F6",
                    "text": "#111111",
                    "muted": "#6E737D",
                    "border": "#E5E5E5",
                    "primary": "#32C759",
                    "secondary": "#111111",
                    "accent": "#32C759",
                    "warning": "#E69B00",
                    "danger": "#E5484D"
                },
                "typography": {
                    "fontFamily": "'SF Pro Display', 'Inter', -apple-system, BlinkMacSystemFont, sans-serif",
                    "monoFamily": "'SF Mono', ui-monospace, monospace",
                    "baseSizePx": 13
                },
                "shape": {
                    "radiusPx": 16,
                    "borderWidthPx": 1,
                    "buttonShape": "pill",
                    "windowStyle": "macos",
                    "density": "spacious"
                },
                "effects": {
                    "glowIntensity": 0,
                    "panelOpacity": 100,
                    "blurPx": 0,
                    "decorationsEnabled": false,
                    "backgroundEffect": 10,
                    "texture": "none"
                },
                "chartStyle": "minimal",
                "iconPack": "minimal",
                "mascot": {
                    "theme": "pure",
                    "cage": "round",
                    "head": "cloud",
                    "faceStyle": "terminal",
                    "barCount": 5,
                    "glow": 0,
                    "texture": false,
                    "bg": "#fafafa",
                    "ink": "#141414",
                    "shell": "#ffffff",
                    "shade": "#d5d9d8",
                    "face": "#151817",
                    "eye": "#a5ffad",
                    "metal": "#303632",
                    "accent": "#32c759"
                }
            }),
            updated_at: now.clone(),
        },
        // 2B. PURE / APPLE MINIMAL (DARK)
        StoredTheme {
            id: "pure-dark".to_string(),
            name: "PURE MINIMAL · Dark".to_string(),
            builtin: true,
            config: json!({
                "id": "pure-dark",
                "family": "pure",
                "name": "PURE MINIMAL · Dark",
                "mode": "dark",
                "palette": {
                    "bg": "#0D0E12",
                    "surface": "#16181E",
                    "surfaceAlt": "#1F222A",
                    "text": "#F5F7FA",
                    "muted": "#8E95A3",
                    "border": "#2B2F3A",
                    "primary": "#30D158",
                    "secondary": "#E5E7EB",
                    "accent": "#30D158",
                    "warning": "#FFD60A",
                    "danger": "#FF453A"
                },
                "typography": {
                    "fontFamily": "'SF Pro Display', 'Inter', -apple-system, BlinkMacSystemFont, sans-serif",
                    "monoFamily": "'SF Mono', ui-monospace, monospace",
                    "baseSizePx": 13
                },
                "shape": {
                    "radiusPx": 16,
                    "borderWidthPx": 1,
                    "buttonShape": "pill",
                    "windowStyle": "macos",
                    "density": "spacious"
                },
                "effects": {
                    "glowIntensity": 0,
                    "panelOpacity": 100,
                    "blurPx": 0,
                    "decorationsEnabled": false,
                    "backgroundEffect": 10,
                    "texture": "none"
                },
                "chartStyle": "minimal",
                "iconPack": "minimal",
                "mascot": {
                    "theme": "pure",
                    "cage": "round",
                    "head": "cloud",
                    "faceStyle": "terminal",
                    "barCount": 5,
                    "glow": 0,
                    "texture": false,
                    "bg": "#14161c",
                    "ink": "#f5f7fa",
                    "shell": "#2c313d",
                    "shade": "#1c2028",
                    "face": "#101216",
                    "eye": "#30d158",
                    "metal": "#8e95a3",
                    "accent": "#30d158"
                }
            }),
            updated_at: now.clone(),
        },
        // 3A. WINDOWS XP / LUNA (LIGHT)
        StoredTheme {
            id: "xp".to_string(),
            name: "WINDOWS XP · Light".to_string(),
            builtin: true,
            config: json!({
                "id": "xp",
                "family": "xp",
                "name": "WINDOWS XP · Light",
                "mode": "light",
                "palette": {
                    "bg": "#ECE9D8",
                    "surface": "#F5F3EA",
                    "surfaceAlt": "#E1DEC9",
                    "text": "#111111",
                    "muted": "#4A5260",
                    "border": "#7F9DB9",
                    "primary": "#0054E3",
                    "secondary": "#316AC5",
                    "accent": "#60BB46",
                    "warning": "#D98A00",
                    "danger": "#C83228"
                },
                "typography": {
                    "fontFamily": "'Tahoma', 'Segoe UI', sans-serif",
                    "monoFamily": "'Lucida Console', 'Consolas', monospace",
                    "baseSizePx": 12
                },
                "shape": {
                    "radiusPx": 4,
                    "borderWidthPx": 2,
                    "buttonShape": "bevel",
                    "windowStyle": "xp",
                    "density": "compact"
                },
                "effects": {
                    "glowIntensity": 0,
                    "panelOpacity": 100,
                    "blurPx": 0,
                    "decorationsEnabled": true,
                    "backgroundEffect": 35,
                    "texture": "luna"
                },
                "chartStyle": "retro",
                "iconPack": "retro",
                "mascot": {
                    "theme": "xp",
                    "cage": "square",
                    "head": "cloud",
                    "faceStyle": "terminal",
                    "barCount": 6,
                    "glow": 0,
                    "texture": false,
                    "bg": "#e9e9dc",
                    "ink": "#173b75",
                    "shell": "#7299f5",
                    "shade": "#354eac",
                    "face": "#162e56",
                    "eye": "#c1ffff",
                    "metal": "#74849f",
                    "accent": "#2180f2"
                }
            }),
            updated_at: now.clone(),
        },
        // 3B. WINDOWS XP / ROYALE NOIR (DARK)
        StoredTheme {
            id: "xp-dark".to_string(),
            name: "WINDOWS XP · Dark".to_string(),
            builtin: true,
            config: json!({
                "id": "xp-dark",
                "family": "xp",
                "name": "WINDOWS XP · Dark",
                "mode": "dark",
                "palette": {
                    "bg": "#1B1E24",
                    "surface": "#252932",
                    "surfaceAlt": "#2F3542",
                    "text": "#EDF1F7",
                    "muted": "#9AA4B5",
                    "border": "#485670",
                    "primary": "#2A75F3",
                    "secondary": "#FF981A",
                    "accent": "#60BB46",
                    "warning": "#FFA726",
                    "danger": "#EF5350"
                },
                "typography": {
                    "fontFamily": "'Tahoma', 'Segoe UI', sans-serif",
                    "monoFamily": "'Lucida Console', 'Consolas', monospace",
                    "baseSizePx": 12
                },
                "shape": {
                    "radiusPx": 4,
                    "borderWidthPx": 2,
                    "buttonShape": "bevel",
                    "windowStyle": "xp",
                    "density": "compact"
                },
                "effects": {
                    "glowIntensity": 0,
                    "panelOpacity": 100,
                    "blurPx": 0,
                    "decorationsEnabled": true,
                    "backgroundEffect": 35,
                    "texture": "luna"
                },
                "chartStyle": "retro",
                "iconPack": "retro",
                "mascot": {
                    "theme": "xp",
                    "cage": "square",
                    "head": "cloud",
                    "faceStyle": "terminal",
                    "barCount": 6,
                    "glow": 0,
                    "texture": false,
                    "bg": "#1f232b",
                    "ink": "#e2ebfa",
                    "shell": "#3c68c9",
                    "shade": "#243f82",
                    "face": "#0f192d",
                    "eye": "#84d2ff",
                    "metal": "#687892",
                    "accent": "#ff981a"
                }
            }),
            updated_at: now.clone(),
        },
        // 4A. BLACKSITE / MONO HACKER (DARK)
        StoredTheme {
            id: "blacksite".to_string(),
            name: "BLACKSITE · Dark".to_string(),
            builtin: true,
            config: json!({
                "id": "blacksite",
                "family": "blacksite",
                "name": "BLACKSITE · Dark",
                "mode": "dark",
                "palette": {
                    "bg": "#000000",
                    "surface": "#0A0A0A",
                    "surfaceAlt": "#050505",
                    "text": "#F5F5F5",
                    "muted": "#777777",
                    "border": "#FFFFFF",
                    "primary": "#FFFFFF",
                    "secondary": "#A0A0A0",
                    "accent": "#FFFFFF",
                    "warning": "#D4D4D4",
                    "danger": "#FFFFFF"
                },
                "typography": {
                    "fontFamily": "'JetBrains Mono', 'IBM Plex Mono', ui-monospace, monospace",
                    "monoFamily": "'JetBrains Mono', ui-monospace, monospace",
                    "baseSizePx": 12
                },
                "shape": {
                    "radiusPx": 0,
                    "borderWidthPx": 1,
                    "buttonShape": "sharp",
                    "windowStyle": "brutalist",
                    "density": "compact"
                },
                "effects": {
                    "glowIntensity": 0,
                    "panelOpacity": 100,
                    "blurPx": 0,
                    "decorationsEnabled": true,
                    "backgroundEffect": 80,
                    "texture": "halftone"
                },
                "chartStyle": "hatched",
                "iconPack": "mono",
                "mascot": {
                    "theme": "blacksite",
                    "cage": "round",
                    "head": "cloud",
                    "faceStyle": "terminal",
                    "barCount": 6,
                    "glow": 0,
                    "texture": true,
                    "bg": "#080808",
                    "ink": "#f1f1ef",
                    "shell": "#d8d8d5",
                    "shade": "#777777",
                    "face": "#111111",
                    "eye": "#ffffff",
                    "metal": "#d6d6d6",
                    "accent": "#ffffff"
                }
            }),
            updated_at: now.clone(),
        },
        // 4B. BLACKSITE / PAPER OPS (LIGHT)
        StoredTheme {
            id: "blacksite-light".to_string(),
            name: "BLACKSITE · Light".to_string(),
            builtin: true,
            config: json!({
                "id": "blacksite-light",
                "family": "blacksite",
                "name": "BLACKSITE · Light",
                "mode": "light",
                "palette": {
                    "bg": "#F4F4F0",
                    "surface": "#FFFFFF",
                    "surfaceAlt": "#EAEAE4",
                    "text": "#0A0A0A",
                    "muted": "#5C5C58",
                    "border": "#0A0A0A",
                    "primary": "#0A0A0A",
                    "secondary": "#555552",
                    "accent": "#0A0A0A",
                    "warning": "#4A4A46",
                    "danger": "#0A0A0A"
                },
                "typography": {
                    "fontFamily": "'JetBrains Mono', 'IBM Plex Mono', ui-monospace, monospace",
                    "monoFamily": "'JetBrains Mono', ui-monospace, monospace",
                    "baseSizePx": 12
                },
                "shape": {
                    "radiusPx": 0,
                    "borderWidthPx": 1,
                    "buttonShape": "sharp",
                    "windowStyle": "brutalist",
                    "density": "compact"
                },
                "effects": {
                    "glowIntensity": 0,
                    "panelOpacity": 100,
                    "blurPx": 0,
                    "decorationsEnabled": true,
                    "backgroundEffect": 75,
                    "texture": "halftone"
                },
                "chartStyle": "hatched",
                "iconPack": "mono",
                "mascot": {
                    "theme": "blacksite",
                    "cage": "round",
                    "head": "cloud",
                    "faceStyle": "terminal",
                    "barCount": 6,
                    "glow": 0,
                    "texture": true,
                    "bg": "#ffffff",
                    "ink": "#0a0a0a",
                    "shell": "#e6e6e0",
                    "shade": "#a8a8a2",
                    "face": "#141414",
                    "eye": "#ffffff",
                    "metal": "#1a1a1a",
                    "accent": "#0a0a0a"
                }
            }),
            updated_at: now,
        },
    ]
}
