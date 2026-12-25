use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Glen Dongo now runs a single character ("Cool") and a single tilted desk layout ("Miring").
/// Legacy `character_style`, `desk_layout`, `desk_tilt`, and per-layout memory keys from
/// older `settings.json` files are migrated cleanly on load and removed on save.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub tap_style: String,        // "hammer" (default) | "hand"
    pub keycap_label_dir: String, // "upright" (default) | "inverted"
    pub keyboard_side: String,    // "left" (default) | "right"
    pub animation_speed: f32,
    pub character_opacity: u32,
    pub react_keyboard: bool,
    pub react_mouse: bool,
    pub close_to_tray: bool,
    pub mirror_character: bool,
    pub theme: String,
    pub accent_color: String,
    pub vcam_bg_mode: String,  // "chroma" | "solid" | "image"
    pub vcam_bg_color: String, // hex e.g. "#00B140"
    pub vcam_bg_image: String, // optional local file path
    pub vcam_width: u32,       // default 720
    pub vcam_height: u32,      // default 1280
    pub vcam_fps: u32,         // 30 or 60
    pub acc_hat: String,          // "none" | 13 hats
    pub acc_headset: String,      // "none" | 7 headsets
    pub acc_glasses: String,      // "none" | 5 glasses
    pub acc_mask: String,         // "none" | 6 masks
    pub acc_wings: String,        // "none" | 2 wings
    pub acc_extra: String,        // "none" | 4 extras
    pub acc_custom_path: String,
    pub acc_custom_x: i32,     // -200..200 scene px offset
    pub acc_custom_y: i32,     // -200..200 scene px offset
    pub acc_custom_scale: u32, // 20..200 percent
    pub acc_custom_layer: String, // "front" | "back"
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            tap_style: "hammer".to_string(),
            keycap_label_dir: "upright".to_string(),
            keyboard_side: "left".to_string(),
            animation_speed: 1.0,
            character_opacity: 100,
            react_keyboard: true,
            react_mouse: true,
            close_to_tray: false,
            mirror_character: false,
            theme: "light".to_string(),
            accent_color: "#F07C42".to_string(),
            vcam_bg_mode: "chroma".to_string(),
            vcam_bg_color: "#00B140".to_string(),
            vcam_bg_image: String::new(),
            vcam_width: 720,
            vcam_height: 1280,
            vcam_fps: 30,
            acc_hat: "none".to_string(),
            acc_headset: "none".to_string(),
            acc_glasses: "none".to_string(),
            acc_mask: "none".to_string(),
            acc_wings: "none".to_string(),
            acc_extra: "none".to_string(),
            acc_custom_path: String::new(),
            acc_custom_x: 0,
            acc_custom_y: 0,
            acc_custom_scale: 100,
            acc_custom_layer: "front".to_string(),
        }
    }
}

impl AppSettings {
    pub fn sanitize(&mut self) {
        self.animation_speed = self.animation_speed.clamp(0.4, 2.2);
        self.character_opacity = self.character_opacity.clamp(25, 100);
        if self.tap_style != "hammer" && self.tap_style != "hand" {
            self.tap_style = "hammer".to_string();
        }
        if self.keycap_label_dir != "upright" && self.keycap_label_dir != "inverted" {
            self.keycap_label_dir = "upright".to_string();
        }
        if self.keyboard_side != "left" && self.keyboard_side != "right" {
            self.keyboard_side = "left".to_string();
        }
        if self.theme != "light" && self.theme != "dark" {
            self.theme = "light".to_string();
        }
        let accent_upper = self.accent_color.to_ascii_uppercase();
        self.accent_color = match accent_upper.as_str() {
            "#F07C42" | "#247356" | "#2B72C9" | "#7A56B8" => accent_upper,
            _ => "#F07C42".to_string(),
        };
        if self.vcam_bg_mode != "chroma"
            && self.vcam_bg_mode != "solid"
            && self.vcam_bg_mode != "image"
        {
            self.vcam_bg_mode = "chroma".to_string();
        }
        if !self.vcam_bg_color.starts_with('#') || self.vcam_bg_color.len() != 7 {
            self.vcam_bg_color = "#00B140".to_string();
        }
        if self.vcam_fps != 30 && self.vcam_fps != 60 {
            self.vcam_fps = 30;
        }
        let valid_res = [(720, 1280), (1080, 1920), (1280, 720), (1920, 1080)];
        if !valid_res.contains(&(self.vcam_width, self.vcam_height)) {
            self.vcam_width = 720;
            self.vcam_height = 1280;
        }
        if !matches!(
            self.acc_hat.as_str(),
            "none"
                | "beanie"
                | "cap_crown"
                | "santa"
                | "catears"
                | "crown"
                | "frog"
                | "bunny"
                | "panda"
                | "shark"
                | "witch"
                | "straw"
                | "beret"
                | "halo"
        ) {
            self.acc_hat = "none".to_string();
        }
        if !matches!(
            self.acc_headset.as_str(),
            "none"
                | "gaming"
                | "matcha"
                | "classic_black"
                | "pink_cat"
                | "white_pro"
                | "red_gaming"
                | "rgb_cat"
        ) {
            self.acc_headset = "none".to_string();
        }
        if !matches!(
            self.acc_glasses.as_str(),
            "none" | "pixel" | "round" | "dark_wayfarer" | "heart_pink" | "monocle"
        ) {
            self.acc_glasses = "none".to_string();
        }
        if !matches!(
            self.acc_mask.as_str(),
            "none"
                | "black_cloth"
                | "white_surgical"
                | "bandana"
                | "kitsune"
                | "med_plus"
                | "tooth_grin"
        ) {
            self.acc_mask = "none".to_string();
        }
        if !matches!(self.acc_wings.as_str(), "none" | "angel" | "bat") {
            self.acc_wings = "none".to_string();
        }
        if !matches!(
            self.acc_extra.as_str(),
            "none" | "devil_horns" | "sparkles" | "ribbon" | "teru"
        ) {
            self.acc_extra = "none".to_string();
        }
        self.acc_custom_x = self.acc_custom_x.clamp(-200, 200);
        self.acc_custom_y = self.acc_custom_y.clamp(-200, 200);
        self.acc_custom_scale = self.acc_custom_scale.clamp(20, 200);
        if self.acc_custom_layer != "front" && self.acc_custom_layer != "back" {
            self.acc_custom_layer = "front".to_string();
        }
    }
}

pub fn settings_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    base.join("GlenDongo").join("settings.json")
}

const LEGACY_KEYS: &[&str] = &[
    "character_style",
    "desk_layout",
    "desk_tilt",
    "facing_label_dir",
    "facing_keyboard_side",
    "tilted_label_dir",
    "tilted_keyboard_side",
];

pub fn load_settings_from_path(path: &Path) -> (AppSettings, bool) {
    let Ok(raw_full) = fs::read_to_string(path) else {
        return (AppSettings::default(), false);
    };
    // Tolerate UTF-8 BOM written by editors / Windows PowerShell 5.1
    let had_bom = raw_full.starts_with('\u{FEFF}');
    let raw = raw_full.trim_start_matches('\u{FEFF}');

    let val = serde_json::from_str::<serde_json::Value>(raw).ok();
    let obj = val.as_ref().and_then(|v| v.as_object());
    let had_legacy_key = obj
        .map(|m| LEGACY_KEYS.iter().any(|k| m.contains_key(*k)))
        .unwrap_or(false);

    let Ok(mut cfg) = serde_json::from_str::<AppSettings>(raw) else {
        return (AppSettings::default(), false);
    };

    let prev_tap = cfg.tap_style.clone();
    let prev_dir = cfg.keycap_label_dir.clone();
    let prev_side = cfg.keyboard_side.clone();

    // Preserve user's tilted preference if migrating from the per-layout memory release
    if let Some(m) = obj {
        if let Some(td) = m.get("tilted_label_dir").and_then(|v| v.as_str()) {
            if td == "upright" || td == "inverted" {
                cfg.keycap_label_dir = td.to_string();
            }
        }
        if let Some(ts) = m.get("tilted_keyboard_side").and_then(|v| v.as_str()) {
            if ts == "left" || ts == "right" {
                cfg.keyboard_side = ts.to_string();
            }
        }
    }

    cfg.sanitize();

    let migrated = had_bom
        || had_legacy_key
        || prev_tap != cfg.tap_style
        || prev_dir != cfg.keycap_label_dir
        || prev_side != cfg.keyboard_side;
    if migrated {
        let _ = save_settings_to_path(path, &cfg);
    }
    (cfg, migrated)
}

pub fn load_settings() -> AppSettings {
    let (cfg, _) = load_settings_from_path(&settings_path());
    cfg
}

pub fn save_settings_to_path(path: &Path, settings: &AppSettings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Gagal membuat folder config: {e}"))?;
    }
    let json =
        serde_json::to_string_pretty(settings).map_err(|e| format!("Gagal serialisasi: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| format!("Gagal menulis pengaturan: {e}"))?;
    fs::rename(&tmp, path).map_err(|e| format!("Gagal menyimpan pengaturan: {e}"))?;
    Ok(())
}

pub fn save_settings_to_disk(settings: &AppSettings) -> Result<(), String> {
    save_settings_to_path(&settings_path(), settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_clamps_out_of_range_values_to_cool_tilted_defaults() {
        let mut s = AppSettings {
            tap_style: "invalid".into(),
            keycap_label_dir: "invalid".into(),
            keyboard_side: "invalid".into(),
            animation_speed: 9.0,
            character_opacity: 5,
            theme: "invalid".into(),
            vcam_bg_mode: "bogus".into(),
            vcam_fps: 99,
            vcam_width: 100,
            vcam_height: 100,
            ..AppSettings::default()
        };
        s.sanitize();
        assert_eq!(s.tap_style, "hammer");
        assert_eq!(s.keycap_label_dir, "upright");
        assert_eq!(s.keyboard_side, "left");
        assert_eq!(s.animation_speed, 2.2);
        assert_eq!(s.character_opacity, 25);
        assert_eq!(s.theme, "light");
        assert_eq!(s.vcam_bg_mode, "chroma");
        assert_eq!(s.vcam_fps, 30);
        assert_eq!((s.vcam_width, s.vcam_height), (720, 1280));
        assert!(!s.close_to_tray);
    }

    #[test]
    fn migrates_legacy_chibi_realistic_and_facing_settings_and_strips_old_keys() {
        let dir = std::env::temp_dir().join(format!(
            "glen-dongo-cool-only-migrate-{}",
            std::process::id()
        ));
        let path = dir.join("settings.json");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // 1. Legacy chibi + facing + custom label_dir/side preserved
        fs::write(
            &path,
            r#"{"character_style":"chibi","desk_layout":"facing","keycap_label_dir":"inverted","keyboard_side":"right","tap_style":"hand"}"#,
        )
        .unwrap();
        let (cfg, migrated) = load_settings_from_path(&path);
        assert!(migrated);
        assert_eq!(cfg.tap_style, "hand");
        assert_eq!(cfg.keycap_label_dir, "inverted");
        assert_eq!(cfg.keyboard_side, "right");
        let raw_after = fs::read_to_string(&path).unwrap();
        assert!(!raw_after.contains("character_style"));
        assert!(!raw_after.contains("desk_layout"));

        // 2. Reloading migrated clean file does not trigger re-migration
        let (cfg2, migrated2) = load_settings_from_path(&path);
        assert!(!migrated2);
        assert_eq!(cfg2.keycap_label_dir, "inverted");
        assert_eq!(cfg2.keyboard_side, "right");

        // 3. Per-layout memory release: prefers tilted_label_dir / tilted_keyboard_side
        fs::write(
            &path,
            r#"{"character_style":"realistic","desk_layout":"facing","keycap_label_dir":"upright","keyboard_side":"left","facing_label_dir":"upright","facing_keyboard_side":"left","tilted_label_dir":"inverted","tilted_keyboard_side":"right"}"#,
        )
        .unwrap();
        let (cfg3, migrated3) = load_settings_from_path(&path);
        assert!(migrated3);
        assert_eq!(cfg3.keycap_label_dir, "inverted");
        assert_eq!(cfg3.keyboard_side, "right");
        let raw3 = fs::read_to_string(&path).unwrap();
        for k in LEGACY_KEYS {
            assert!(!raw3.contains(k), "legacy key {k} should be stripped");
        }

        // 4. UTF-8 BOM + unknown legacy desk_tilt migrates cleanly without losing values
        fs::write(
            &path,
            "\u{FEFF}{\"desk_tilt\":\"flat\",\"character_style\":\"mystery\",\"keycap_label_dir\":\"upright\",\"keyboard_side\":\"right\"}",
        )
        .unwrap();
        let (cfg4, migrated4) = load_settings_from_path(&path);
        assert!(migrated4);
        assert_eq!(cfg4.keycap_label_dir, "upright");
        assert_eq!(cfg4.keyboard_side, "right");
        assert!(!fs::read_to_string(&path).unwrap().starts_with('\u{FEFF}'));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn dark_theme_persists_and_survives_reload() {
        let dir = std::env::temp_dir().join(format!(
            "glen-dongo-theme-persist-{}",
            std::process::id()
        ));
        let path = dir.join("settings.json");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let dark = AppSettings {
            theme: "dark".into(),
            ..AppSettings::default()
        };
        save_settings_to_path(&path, &dark).unwrap();
        let (loaded, migrated) = load_settings_from_path(&path);
        assert!(!migrated);
        assert_eq!(loaded.theme, "dark");

        fs::write(&path, r#"{"theme":"neon"}"#).unwrap();
        let (fallback, _) = load_settings_from_path(&path);
        assert_eq!(fallback.theme, "light");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn accessory_settings_clamp_and_sanitize() {
        let mut s = AppSettings {
            acc_hat: "spaceship".into(),
            acc_headset: "banana".into(),
            acc_glasses: "laser".into(),
            acc_mask: "bucket".into(),
            acc_wings: "jetpack".into(),
            acc_extra: "meteor".into(),
            acc_custom_x: 999,
            acc_custom_y: -999,
            acc_custom_scale: 5,
            acc_custom_layer: "side".into(),
            ..AppSettings::default()
        };
        s.sanitize();
        assert_eq!(s.acc_hat, "none");
        assert_eq!(s.acc_headset, "none");
        assert_eq!(s.acc_glasses, "none");
        assert_eq!(s.acc_mask, "none");
        assert_eq!(s.acc_wings, "none");
        assert_eq!(s.acc_extra, "none");
        assert_eq!(s.acc_custom_x, 200);
        assert_eq!(s.acc_custom_y, -200);
        assert_eq!(s.acc_custom_scale, 20);
        assert_eq!(s.acc_custom_layer, "front");

        let mut valid = AppSettings {
            acc_hat: "shark".into(),
            acc_headset: "rgb_cat".into(),
            acc_glasses: "pixel".into(),
            acc_mask: "kitsune".into(),
            acc_wings: "angel".into(),
            acc_extra: "teru".into(),
            ..AppSettings::default()
        };
        valid.sanitize();
        assert_eq!(valid.acc_hat, "shark");
        assert_eq!(valid.acc_headset, "rgb_cat");
        assert_eq!(valid.acc_glasses, "pixel");
        assert_eq!(valid.acc_mask, "kitsune");
        assert_eq!(valid.acc_wings, "angel");
        assert_eq!(valid.acc_extra, "teru");
    }

    #[test]
    fn accent_color_sanitizes_to_supported_presets() {
        let mut ok = AppSettings {
            accent_color: "#2b72c9".into(),
            ..AppSettings::default()
        };
        ok.sanitize();
        assert_eq!(ok.accent_color, "#2B72C9");

        let mut bad = AppSettings {
            accent_color: "#123456".into(),
            ..AppSettings::default()
        };
        bad.sanitize();
        assert_eq!(bad.accent_color, "#F07C42");
    }
}
