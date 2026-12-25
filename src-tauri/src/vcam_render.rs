//! Pure-Rust software frame compositor for Glen Dongo Virtual Camera.
//!
//! Renders the Cool character on the single tilted beveled cream-desk Bongo scene
//! (15-key compact keyboard, big exposed-button mouse, dark-wristed paws, heroic hammer)
//! directly into a bottom-up BGR24 buffer (DirectShow `MEDIASUBTYPE_RGB24`), zero Tauri IPC.
//! Supports all 4 combinations: (Kiri | Kanan) x (Tegak | Terbalik), identical to `bongo-stage.ts`.

use crate::settings::AppSettings;
use image::imageops::FilterType;
use image::RgbaImage;
use serde::Deserialize;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, LineCap, Paint, PathBuilder, Pixmap, PixmapPaint,
    Rect, Stroke, Transform,
};

const COOL_NORMAL_PNG: &[u8] = include_bytes!("../../public/layers/cool-normal.png");
const COOL_KAGET_PNG: &[u8] = include_bytes!("../../public/layers/cool-kaget.png");
const COOL_KETAWA_PNG: &[u8] = include_bytes!("../../public/layers/cool-ketawa.png");
const COOL_KETIBAN_PNG: &[u8] = include_bytes!("../../public/layers/cool-ketiban.png");
const HAMMER_PNG: &[u8] = include_bytes!("../../public/layers/hammer.png");
const MOUSE_ATLAS_PNG: &[u8] = include_bytes!("../../public/layers/mouse-atlas.png");

const DESK_TILTED_LU_PNG: &[u8] = include_bytes!("../../public/layers/desk-tilted-left-upright.png");
const KEYS_TILTED_LU_PNG: &[u8] = include_bytes!("../../public/layers/keys-pressed-tilted-left-upright.png");
const DESK_TILTED_LI_PNG: &[u8] = include_bytes!("../../public/layers/desk-tilted-left-inverted.png");
const KEYS_TILTED_LI_PNG: &[u8] = include_bytes!("../../public/layers/keys-pressed-tilted-left-inverted.png");
const DESK_TILTED_RU_PNG: &[u8] = include_bytes!("../../public/layers/desk-tilted-right-upright.png");
const KEYS_TILTED_RU_PNG: &[u8] = include_bytes!("../../public/layers/keys-pressed-tilted-right-upright.png");
const DESK_TILTED_RI_PNG: &[u8] = include_bytes!("../../public/layers/desk-tilted-right-inverted.png");
const KEYS_TILTED_RI_PNG: &[u8] = include_bytes!("../../public/layers/keys-pressed-tilted-right-inverted.png");

const DESK_KEYMAP_JSON: &str = include_str!("../../public/layers/desk-keymap.json");

const SCENE_W: f32 = 600.0;
const SCENE_H: f32 = 420.0;

// Heroic hammer scale matching bongo-stage.ts & mockup
const HAMMER_SCALE: f32 = 0.49;
const HAMMER_GRIP_X: f32 = 86.0;
const HAMMER_GRIP_Y: f32 = 200.0;
const HAMMER_STRIKE_X: f32 = 172.0;
const HAMMER_STRIKE_Y: f32 = 152.0;
const HAMMER_VX: f32 = (HAMMER_STRIKE_X - HAMMER_GRIP_X) * HAMMER_SCALE;
const HAMMER_VY: f32 = (HAMMER_STRIKE_Y - HAMMER_GRIP_Y) * HAMMER_SCALE;

const COOL_HOLD_DUR: Duration = Duration::from_millis(500);
const COOL_KETIBAN_MIN_DUR: Duration = Duration::from_millis(700);
const COOL_SHAKE_DUR_MS: f32 = 240.0;

const BIT_SHIFT: u16 = 1 << 12;
const BIT_CTRL: u16 = 1 << 13;
const BIT_ALT: u16 = 1 << 14;
const BIT_OTHER: u16 = 1 << 15;
const BIT_SPACE: u16 = 1 << 11;
const COOL_BITS: [u16; 5] = [1 << 0, 1 << 1, 1 << 2, 1 << 3, BIT_SPACE];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeskMode {
    LeftUpright,
    LeftInverted,
    RightUpright,
    RightInverted,
}

impl DeskMode {
    fn from_cfg(cfg: &AppSettings) -> Self {
        let right = cfg.keyboard_side == "right";
        let inverted = cfg.keycap_label_dir == "inverted";
        match (right, inverted) {
            (false, false) => DeskMode::LeftUpright,
            (false, true) => DeskMode::LeftInverted,
            (true, false) => DeskMode::RightUpright,
            (true, true) => DeskMode::RightInverted,
        }
    }

    fn keymap_tag(self) -> &'static str {
        match self {
            DeskMode::LeftUpright => "left-upright",
            DeskMode::LeftInverted => "left-inverted",
            DeskMode::RightUpright => "right-upright",
            DeskMode::RightInverted => "right-inverted",
        }
    }

    fn flip_hammer(self) -> bool {
        matches!(self, DeskMode::RightUpright | DeskMode::RightInverted)
    }

    fn idle_hammer(self) -> (f32, f32, f32) {
        if self.flip_hammer() {
            (542.0, 206.0, 16.0)
        } else {
            (58.0, 206.0, -16.0)
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
struct AtlasRect {
    ax: u32,
    ay: u32,
    aw: u32,
    ah: u32,
    dx: f32,
    dy: f32,
    dw: f32,
    dh: f32,
}

#[derive(Debug, Clone, Deserialize)]
struct KeyMapItem {
    key: String,
    #[allow(dead_code)]
    polygon: Vec<[f32; 2]>,
    cx: f32,
    cy: f32,
    atlas: AtlasRect,
}

#[derive(Debug, Clone, Deserialize)]
struct MouseMeta {
    frame_w: f32,
    frame_h: f32,
    pivot_x: f32,
    pivot_y: f32,
    out_frame_w: u32,
    out_frame_h: u32,
}

#[derive(Debug, Clone, Deserialize)]
struct DeskModeMap {
    homography: [f64; 9],
    #[serde(default)]
    mouse_uv: Option<[f32; 2]>,
    keys: HashMap<String, KeyMapItem>,
}

#[derive(Debug, Clone, Deserialize)]
struct DeskKeymap {
    mouse_meta: MouseMeta,
    tilted_variants: HashMap<String, DeskModeMap>,
}

fn bit_for_key_name(name: &str) -> u16 {
    match name {
        "W" => 1 << 0,
        "A" => 1 << 1,
        "S" => 1 << 2,
        "D" => 1 << 3,
        "X" => 1 << 4,
        "C" => 1 << 5,
        "Z" => 1 << 6,
        "1" => 1 << 7,
        "2" => 1 << 8,
        "3" => 1 << 9,
        "4" => 1 << 10,
        "Space" => BIT_SPACE,
        "Shift" => BIT_SHIFT,
        "Ctrl" => BIT_CTRL,
        "Alt" => BIT_ALT,
        _ => BIT_OTHER,
    }
}

fn rot_for_key_bit(bit: u16, flip_x: bool) -> f32 {
    let r = if bit == (1 << 7) || bit == BIT_SHIFT || bit == BIT_CTRL {
        -6.0
    } else if bit == (1 << 1) || bit == (1 << 8) || bit == (1 << 6) {
        -4.0
    } else if bit == (1 << 3) || bit == (1 << 5) || bit == BIT_SPACE {
        3.0
    } else if bit == BIT_OTHER {
        6.0
    } else {
        -2.0
    };
    if flip_x { -r } else { r }
}

fn project_pt_h(h: &[f64; 9], u: f32, v: f32) -> (f32, f32) {
    let uf = u as f64;
    let vf = v as f64;
    let px = h[0] * uf + h[1] * vf + h[2];
    let py = h[3] * uf + h[4] * vf + h[5];
    let pw = h[6] * uf + h[7] * vf + h[8];
    ((px / pw) as f32, (py / pw) as f32)
}

fn project_frame_h(h: &[f64; 9], u: f32, v: f32) -> (f32, f32, f32, f32, f32) {
    let (x0, y0) = project_pt_h(h, u, v);
    let (x1, y1) = project_pt_h(h, u + 1.0, v);
    let (x2, y2) = project_pt_h(h, u, v + 1.0);
    let ang = (y1 - y0).atan2(x1 - x0).to_degrees();
    let sx = (x1 - x0).hypot(y1 - y0);
    let sy = (x2 - x0).hypot(y2 - y0);
    (x0, y0, ang, sx, sy)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoolExpr {
    Normal = 0,
    Kaget = 1,
    Ketawa = 2,
    Ketiban = 3,
}

fn cool_expr_for_bit(bit: u16) -> Option<CoolExpr> {
    match bit {
        1 | 2 => Some(CoolExpr::Kaget),
        4 | 8 => Some(CoolExpr::Ketawa),
        b if b == BIT_SPACE => Some(CoolExpr::Ketiban),
        _ => None,
    }
}

#[derive(Debug)]
pub struct CoolExprTracker {
    prev_mask: u16,
    held_order: Vec<u16>,
    active: CoolExpr,
    hold_until: Option<Instant>,
    ketiban_start: Option<Instant>,
    shake_start: Option<Instant>,
}

impl Default for CoolExprTracker {
    fn default() -> Self {
        Self {
            prev_mask: 0,
            held_order: Vec::new(),
            active: CoolExpr::Normal,
            hold_until: None,
            ketiban_start: None,
            shake_start: None,
        }
    }
}

impl CoolExprTracker {
    #[cfg(test)]
    pub fn update_at(&mut self, key_mask: u16, now: Instant) -> CoolExpr {
        self.update_with_shake_at(key_mask, now).0
    }

    pub fn update_with_shake_at(&mut self, key_mask: u16, now: Instant) -> (CoolExpr, f32, f32) {
        let cur = key_mask & (0x0F | BIT_SPACE);
        let newly_down = cur & !self.prev_mask;
        let newly_up = self.prev_mask & !cur;

        if newly_up != 0 {
            self.held_order.retain(|b| (newly_up & *b) == 0);
        }
        let mut space_just_pressed = false;
        for bit in COOL_BITS {
            if (newly_down & bit) != 0 {
                self.held_order.retain(|b| *b != bit);
                self.held_order.push(bit);
                if bit == BIT_SPACE {
                    space_just_pressed = true;
                }
            }
        }

        if let Some(&last_bit) = self.held_order.last() {
            if let Some(expr) = cool_expr_for_bit(last_bit) {
                self.active = expr;
                self.hold_until = None;
                if expr == CoolExpr::Ketiban {
                    if space_just_pressed || self.ketiban_start.is_none() {
                        self.ketiban_start = Some(now);
                    }
                    if space_just_pressed {
                        self.shake_start = Some(now);
                    }
                } else {
                    self.ketiban_start = None;
                    self.shake_start = None;
                }
            }
        } else if newly_up != 0 {
            let mut deadline = now + COOL_HOLD_DUR;
            if self.active == CoolExpr::Ketiban {
                if let Some(kstart) = self.ketiban_start {
                    deadline = deadline.max(kstart + COOL_KETIBAN_MIN_DUR);
                }
            }
            self.hold_until = Some(deadline);
        } else if let Some(deadline) = self.hold_until {
            if now >= deadline {
                self.active = CoolExpr::Normal;
                self.hold_until = None;
                self.ketiban_start = None;
                self.shake_start = None;
            }
        }

        let (shake_dx, shake_dy) = if self.active == CoolExpr::Ketiban {
            if let Some(sstart) = self.shake_start {
                let age = now.saturating_duration_since(sstart).as_secs_f32() * 1000.0;
                if age < COOL_SHAKE_DUR_MS {
                    let decay = 1.0 - age / COOL_SHAKE_DUR_MS;
                    let c = (age * 0.09).cos();
                    (c * 4.5 * decay, c.abs() * 1.8 * decay)
                } else {
                    self.shake_start = None;
                    (0.0, 0.0)
                }
            } else {
                (0.0, 0.0)
            }
        } else {
            self.shake_start = None;
            (0.0, 0.0)
        };

        self.prev_mask = cur;
        (self.active, shake_dx, shake_dy)
    }
}

fn hammer_grip_for_target(tx: f32, ty: f32, angle_deg: f32, flip_x: bool) -> (f32, f32) {
    let eff_ang = if flip_x { -angle_deg } else { angle_deg };
    let eff_vx = if flip_x { -HAMMER_VX } else { HAMMER_VX };
    let rad = eff_ang.to_radians();
    let (s, c) = rad.sin_cos();
    let rvx = eff_vx * c - HAMMER_VY * s;
    let rvy = eff_vx * s + HAMMER_VY * c;
    (tx - rvx, ty - rvy)
}

#[derive(Debug, Clone)]
pub struct HammerTracker {
    prev_mask: u16,
    prev_mode: DeskMode,
    initialized: bool,
    active_target_bit: Option<u16>,
    strike_elapsed_ms: f32,
    burst_active: bool,
    strike_triggered: bool,
    pub gx: f32,
    pub gy: f32,
    pub rot: f32,
    pub spark_alpha: f32,
    pub spark_x: f32,
    pub spark_y: f32,
    last_now: Option<Instant>,
    pub settled: bool,
}

impl Default for HammerTracker {
    fn default() -> Self {
        let (gx, gy, rot) = DeskMode::LeftUpright.idle_hammer();
        Self {
            prev_mask: 0,
            prev_mode: DeskMode::LeftUpright,
            initialized: false,
            active_target_bit: None,
            strike_elapsed_ms: 0.0,
            burst_active: false,
            strike_triggered: false,
            gx,
            gy,
            rot,
            spark_alpha: 0.0,
            spark_x: 0.0,
            spark_y: 0.0,
            last_now: None,
            settled: true,
        }
    }
}

impl HammerTracker {
    fn reset_for_mode(&mut self, mode: DeskMode) {
        let (gx, gy, rot) = mode.idle_hammer();
        *self = Self {
            prev_mode: mode,
            initialized: true,
            gx,
            gy,
            rot,
            ..Self::default()
        };
    }

    #[cfg(test)]
    fn update_at(&mut self, key_mask: u16, speed: f32, now: Instant) -> (i32, i32, i32, u8) {
        self.update_with_target(key_mask, speed, DeskMode::LeftUpright, now, |b| {
            if b == (1 << 0) {
                (160.0, 315.0)
            } else {
                (200.0, 340.0)
            }
        })
    }

    fn update_with_target<F>(
        &mut self,
        key_mask: u16,
        speed: f32,
        mode: DeskMode,
        now: Instant,
        target_fn: F,
    ) -> (i32, i32, i32, u8)
    where
        F: Fn(u16) -> (f32, f32),
    {
        let (idle_gx, idle_gy, idle_rot) = mode.idle_hammer();
        let flip_x = mode.flip_hammer();
        if !self.initialized || self.prev_mode != mode {
            self.initialized = true;
            self.prev_mode = mode;
            self.gx = idle_gx;
            self.gy = idle_gy;
            self.rot = idle_rot;
            self.spark_alpha = 0.0;
            self.burst_active = false;
            self.active_target_bit = None;
            self.last_now = None;
            self.settled = true;
        }

        let speed = speed.clamp(0.4, 2.2);
        let newly_down = key_mask & !self.prev_mask;
        self.prev_mask = key_mask;

        let active_key_bit = (0..16u16)
            .find(|&i| (key_mask & (1 << i)) != 0)
            .map(|i| 1u16 << i);
        if newly_down != 0 {
            let hit_bit = (0..16u16)
                .find(|&i| (newly_down & (1 << i)) != 0)
                .map(|i| 1u16 << i);
            self.active_target_bit = hit_bit;
            self.strike_elapsed_ms = 0.0;
            self.burst_active = true;
            self.strike_triggered = false;
            self.settled = false;
            self.last_now = Some(now);
        }

        if self.settled && active_key_bit.is_none() {
            return self.quantized();
        }
        self.settled = false;

        let dt_ms = self
            .last_now
            .map(|prev| now.saturating_duration_since(prev).as_secs_f32() * 1000.0)
            .unwrap_or(33.0)
            .clamp(8.0, 80.0);
        self.last_now = Some(now);
        self.strike_elapsed_ms += dt_ms * speed;

        if self.burst_active && self.strike_elapsed_ms >= 130.0 && active_key_bit.is_none() {
            self.burst_active = false;
        }

        let strike_bit = if self.burst_active && self.strike_elapsed_ms < 130.0 {
            self.active_target_bit
        } else if let Some(b) = active_key_bit {
            if self.active_target_bit != Some(b) {
                self.active_target_bit = Some(b);
                self.strike_elapsed_ms = 165.0;
            }
            Some(b)
        } else {
            self.active_target_bit = None;
            None
        };

        self.spark_alpha = (self.spark_alpha - (dt_ms / 170.0) * speed).max(0.0);

        let (goal_gx, goal_gy, goal_rot, move_alpha, rot_alpha) = if let Some(bit) = strike_bit {
            let (tx, ty) = target_fn(bit);
            let e = self.strike_elapsed_ms;
            if e < 30.0 {
                let r = if flip_x { 22.0 } else { -22.0 };
                let (gx, gy) = hammer_grip_for_target(tx, ty - 10.0, -22.0, flip_x);
                (gx, gy, r, (0.72 * speed).min(1.0), (0.80 * speed).min(1.0))
            } else if e < 92.0 {
                let r = if flip_x { -26.0 } else { 26.0 };
                let (gx, gy) = hammer_grip_for_target(tx, ty + 1.0, 26.0, flip_x);
                if !self.strike_triggered {
                    self.strike_triggered = true;
                    self.spark_alpha = 1.0;
                    self.spark_x = tx;
                    self.spark_y = ty;
                }
                (gx, gy, r, (0.90 * speed).min(1.0), (0.92 * speed).min(1.0))
            } else if e < 160.0 {
                let r = if flip_x { -14.0 } else { 14.0 };
                let (gx, gy) = hammer_grip_for_target(tx, ty - 5.0, 14.0, flip_x);
                (gx, gy, r, (0.75 * speed).min(1.0), (0.78 * speed).min(1.0))
            } else {
                let r = if flip_x { -22.0 } else { 22.0 };
                let (gx, gy) = hammer_grip_for_target(tx, ty, 22.0, flip_x);
                (gx, gy, r, (0.65 * speed).min(1.0), (0.70 * speed).min(1.0))
            }
        } else {
            (idle_gx, idle_gy, idle_rot, (0.34 * speed).min(1.0), (0.38 * speed).min(1.0))
        };

        self.gx += (goal_gx - self.gx) * move_alpha;
        self.gy += (goal_gy - self.gy) * move_alpha;
        self.rot += (goal_rot - self.rot) * rot_alpha;

        if active_key_bit.is_none()
            && !self.burst_active
            && (self.gx - idle_gx).abs() < 0.25
            && (self.gy - idle_gy).abs() < 0.25
            && (self.rot - idle_rot).abs() < 0.25
            && self.spark_alpha < 0.02
        {
            self.gx = idle_gx;
            self.gy = idle_gy;
            self.rot = idle_rot;
            self.spark_alpha = 0.0;
            self.last_now = None;
            self.settled = true;
        } else if active_key_bit.is_some()
            && !self.burst_active
            && self.strike_elapsed_ms >= 220.0
            && (self.gx - goal_gx).abs() < 0.2
            && (self.gy - goal_gy).abs() < 0.2
            && (self.rot - goal_rot).abs() < 0.2
            && self.spark_alpha < 0.02
        {
            self.gx = goal_gx;
            self.gy = goal_gy;
            self.rot = goal_rot;
            self.spark_alpha = 0.0;
        }

        self.quantized()
    }

    pub fn quantized(&self) -> (i32, i32, i32, u8) {
        (
            (self.gx * 10.0).round() as i32,
            (self.gy * 10.0).round() as i32,
            (self.rot * 10.0).round() as i32,
            (self.spark_alpha * 100.0).round() as u8,
        )
    }
}

struct CachedKeyOverlay {
    bit: u16,
    dx: f32,
    dy: f32,
    dw: f32,
    dh: f32,
    pm: Pixmap,
}

struct LoadedModeAssets {
    desk: RgbaImage,
    overlays: Vec<CachedKeyOverlay>,
    targets: Vec<(u16, f32, f32)>,
    homography: [f64; 9],
    mouse_uv: [f32; 2],
}

pub struct VCamRenderer {
    cool_normal: RgbaImage,
    cool_kaget: RgbaImage,
    cool_ketawa: RgbaImage,
    cool_ketiban: RgbaImage,
    mouse_frames: [Pixmap; 4],
    mouse_meta: MouseMeta,
    hammer_pm: Pixmap,
    keymap: DeskKeymap,
    modes: [Option<LoadedModeAssets>; 4],
    cool_tracker: CoolExprTracker,
    hammer_tracker: HammerTracker,
    cached_bg_path: String,
    cached_bg_size: (u32, u32),
    cached_bg_rgba: Option<Vec<u8>>,
    cached_acc_path: String,
    cached_acc_img: Option<RgbaImage>,
    cached_desk_key: Option<(u32, u32, u8, bool)>,
    cached_desk_y: i32,
    cached_desk_pm: Option<Pixmap>,
    cached_cool_size: (u32, u32),
    cached_cool_imgs: Option<[RgbaImage; 4]>,
    pixmap: Pixmap,
    pub bgr24: Vec<u8>,
    last_state_key: Option<(u16, u8, i16, i16, u8, (i16, i16), (i32, i32, i32, u8), String)>,
}

fn decode_png(bytes: &[u8]) -> RgbaImage {
    image::load_from_memory(bytes)
        .expect("bundled layer PNG missing/invalid")
        .into_rgba8()
}

fn rgba_to_premul_pixmap(img: &RgbaImage) -> Pixmap {
    let mut pm = Pixmap::new(img.width(), img.height()).expect("premul pixmap alloc");
    let dst = pm.data_mut();
    for (i, px) in img.pixels().enumerate() {
        let a = px[3] as f32 / 255.0;
        let idx = i * 4;
        dst[idx] = (px[0] as f32 * a).round().min(255.0) as u8;
        dst[idx + 1] = (px[1] as f32 * a).round().min(255.0) as u8;
        dst[idx + 2] = (px[2] as f32 * a).round().min(255.0) as u8;
        dst[idx + 3] = px[3];
    }
    pm
}

fn load_mode_assets(desk_bytes: &[u8], keys_bytes: &[u8], m: &DeskModeMap) -> LoadedModeAssets {
    let atlas = decode_png(keys_bytes);
    let mut overlays = Vec::new();
    let mut targets = Vec::new();
    for item in m.keys.values() {
        let r = &item.atlas;
        let cropped = image::imageops::crop_imm(&atlas, r.ax, r.ay, r.aw, r.ah).to_image();
        let bit = bit_for_key_name(&item.key);
        overlays.push(CachedKeyOverlay {
            bit,
            dx: r.dx,
            dy: r.dy,
            dw: r.dw,
            dh: r.dh,
            pm: rgba_to_premul_pixmap(&cropped),
        });
        targets.push((bit, item.cx, item.cy - 2.0));
    }
    LoadedModeAssets {
        desk: decode_png(desk_bytes),
        overlays,
        targets,
        homography: m.homography,
        mouse_uv: m.mouse_uv.unwrap_or([495.0, 349.0]),
    }
}

fn parse_hex_rgb(hex: &str) -> (u8, u8, u8) {
    let s = hex.trim_start_matches('#');
    if s.len() == 6 {
        let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(0x00);
        let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(0xB1);
        let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(0x40);
        return (r, g, b);
    }
    (0x00, 0xB1, 0x40)
}

fn fill_round_rect(
    pm: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    fill: Color,
    stroke: Option<(Color, f32)>,
    tf: Transform,
) {
    let r = r.min(w * 0.5).min(h * 0.5);
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.quad_to(x + w, y, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.quad_to(x + w, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.quad_to(x, y + h, x, y + h - r);
    pb.line_to(x, y + r);
    pb.quad_to(x, y, x + r, y);
    pb.close();
    if let Some(path) = pb.finish() {
        let mut p = Paint::default();
        p.set_color(fill);
        p.anti_alias = true;
        pm.fill_path(&path, &p, FillRule::Winding, tf, None);
        if let Some((sc, sw)) = stroke {
            let mut sp = Paint::default();
            sp.set_color(sc);
            sp.anti_alias = true;
            let st = Stroke {
                width: sw,
                line_cap: LineCap::Round,
                ..Stroke::default()
            };
            pm.stroke_path(&path, &sp, &st, tf, None);
        }
    }
}

fn blit_rgba_exact(
    dst: &mut Pixmap,
    src: &RgbaImage,
    dx: f32,
    dy: f32,
    mirror: bool,
    opacity: f32,
) {
    let out_w = dst.width() as i32;
    let out_h = dst.height() as i32;
    let buf = dst.data_mut();
    let sw_i = src.width() as i32;
    let sh_i = src.height() as i32;
    if sw_i <= 0 || sh_i <= 0 {
        return;
    }
    let ox = dx.round() as i32;
    let oy = dy.round() as i32;
    let raw = src.as_raw();
    let sw_u = src.width() as usize;

    for y in 0..sh_i {
        let dy_i = oy + y;
        if dy_i < 0 || dy_i >= out_h {
            continue;
        }
        let srow = y as usize * sw_u;
        let drow = dy_i as usize * out_w as usize;
        for x in 0..sw_i {
            let dx_i = ox + x;
            if dx_i < 0 || dx_i >= out_w {
                continue;
            }
            let sx = if mirror { (sw_i - 1 - x) as usize } else { x as usize };
            let sidx = (srow + sx) * 4;
            let sa = (raw[sidx + 3] as f32 / 255.0) * opacity;
            if sa <= 0.004 {
                continue;
            }
            let idx = (drow + dx_i as usize) * 4;
            let inv = 1.0 - sa;
            buf[idx] = (raw[sidx] as f32 * sa + buf[idx] as f32 * inv).round().min(255.0) as u8;
            buf[idx + 1] = (raw[sidx + 1] as f32 * sa + buf[idx + 1] as f32 * inv).round().min(255.0) as u8;
            buf[idx + 2] = (raw[sidx + 2] as f32 * sa + buf[idx + 2] as f32 * inv).round().min(255.0) as u8;
            buf[idx + 3] = (sa * 255.0 + buf[idx + 3] as f32 * inv).round().min(255.0) as u8;
        }
    }
}

fn draw_paw(
    pm: &mut Pixmap,
    rot_deg: f32,
    down: bool,
    paw_scale: f32,
    tf_base: Transform,
) {
    let tf = tf_base.pre_rotate(rot_deg).pre_scale(paw_scale, paw_scale);
    let mut sb = PathBuilder::new();
    let sy = if down { 11.0 } else { 14.0 };
    sb.push_oval(Rect::from_xywh(-21.0, sy - 6.5, 42.0, 13.0).unwrap());
    if let Some(p) = sb.finish() {
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(27, 17, 16, if down { 38 } else { 58 }));
        paint.anti_alias = true;
        pm.fill_path(&p, &paint, FillRule::Winding, tf, None);
    }

    let py = if down { -1.0 } else { -13.0 };
    let paw_h = if down { 28.0 } else { 33.0 };
    let skin = Color::from_rgba8(0xFC, 0xC7, 0x9A, 255);
    let shade = Color::from_rgba8(0xF3, 0xB3, 0x80, 235);
    let ink = Color::from_rgba8(0x1B, 0x11, 0x10, 255);
    let wrist = Color::from_rgba8(0x2B, 0x21, 0x22, 255);
    let wrist_hi = Color::from_rgba8(0x4F, 0x40, 0x42, 255);

    fill_round_rect(pm, -21.0, py - 18.0, 42.0, paw_h, 15.0, skin, Some((ink, 3.8)), tf);

    let mut shb = PathBuilder::new();
    shb.move_to(-14.0, py + paw_h - 24.0);
    shb.quad_to(0.0, py + paw_h - 19.0, 14.0, py + paw_h - 24.0);
    if let Some(p) = shb.finish() {
        let mut sp = Paint::default();
        sp.set_color(shade);
        sp.anti_alias = true;
        let st = Stroke { width: 2.8, line_cap: LineCap::Round, ..Stroke::default() };
        pm.stroke_path(&p, &sp, &st, tf, None);
    }
    for fx in [-8.5_f32, 0.0, 8.5] {
        let mut fb = PathBuilder::new();
        fb.move_to(fx, py + paw_h - 23.0);
        fb.line_to(fx, py + paw_h - 18.0);
        if let Some(p) = fb.finish() {
            let mut fp = Paint::default();
            fp.set_color(ink);
            fp.anti_alias = true;
            let st = Stroke { width: 2.7, line_cap: LineCap::Round, ..Stroke::default() };
            pm.stroke_path(&p, &fp, &st, tf, None);
        }
    }
    fill_round_rect(pm, -19.0, py - 21.0, 38.0, 16.0, 7.5, wrist, Some((ink, 3.8)), tf);
    let mut hb = PathBuilder::new();
    hb.move_to(-10.0, py - 15.0);
    hb.quad_to(0.0, py - 18.0, 10.0, py - 15.0);
    if let Some(p) = hb.finish() {
        let mut hp = Paint::default();
        hp.set_color(wrist_hi);
        hp.anti_alias = true;
        let st = Stroke { width: 2.4, line_cap: LineCap::Round, ..Stroke::default() };
        pm.stroke_path(&p, &hp, &st, tf, None);
    }
}

fn draw_headset_vec(pm: &mut Pixmap, kind: &str, tf: Transform) {
    if kind == "none" {
        return;
    }
    let is_matcha = kind == "matcha";
    let shell = if is_matcha {
        Color::from_rgba8(0xF3, 0xF1, 0xEC, 255)
    } else {
        Color::from_rgba8(0x26, 0x2A, 0x2E, 255)
    };
    let shell_hi = if is_matcha {
        Color::from_rgba8(0xFF, 0xFF, 0xFF, 165)
    } else {
        Color::from_rgba8(0x44, 0x4B, 0x52, 165)
    };
    let accent = if is_matcha {
        Color::from_rgba8(0x24, 0x73, 0x56, 255)
    } else {
        Color::from_rgba8(0xF0, 0x7C, 0x42, 255)
    };
    let accent_glow = if is_matcha {
        Color::from_rgba8(0x4F, 0xB2, 0x8D, 225)
    } else {
        Color::from_rgba8(0xFF, 0xA8, 0x6B, 225)
    };
    let cushion = if is_matcha {
        Color::from_rgba8(0x3A, 0x44, 0x3E, 255)
    } else {
        Color::from_rgba8(0x18, 0x1A, 0x1D, 255)
    };
    let ink = Color::from_rgba8(0x1B, 0x11, 0x10, 255);

    let mut arch = PathBuilder::new();
    arch.move_to(188.0, 180.0);
    arch.cubic_to(188.0, 52.0, 232.0, 14.0, 299.0, 14.0);
    arch.cubic_to(366.0, 14.0, 410.0, 52.0, 410.0, 180.0);
    if let Some(p) = arch.finish() {
        let mut p_ink = Paint::default();
        p_ink.set_color(ink);
        p_ink.anti_alias = true;
        pm.stroke_path(&p, &p_ink, &Stroke { width: 19.0, line_cap: LineCap::Round, ..Stroke::default() }, tf, None);
        let mut p_sh = Paint::default();
        p_sh.set_color(shell);
        p_sh.anti_alias = true;
        pm.stroke_path(&p, &p_sh, &Stroke { width: 12.0, line_cap: LineCap::Round, ..Stroke::default() }, tf, None);
    }

    let mut pad = PathBuilder::new();
    pad.move_to(248.0, 25.0);
    pad.cubic_to(266.0, 16.0, 332.0, 16.0, 350.0, 25.0);
    if let Some(p) = pad.finish() {
        let mut pp = Paint::default();
        pp.set_color(accent);
        pp.anti_alias = true;
        pm.stroke_path(&p, &pp, &Stroke { width: 7.5, line_cap: LineCap::Round, ..Stroke::default() }, tf, None);
    }
    let mut hi = PathBuilder::new();
    hi.move_to(258.0, 20.0);
    hi.cubic_to(274.0, 14.0, 324.0, 14.0, 340.0, 20.0);
    if let Some(p) = hi.finish() {
        let mut ph = Paint::default();
        ph.set_color(shell_hi);
        ph.anti_alias = true;
        pm.stroke_path(&p, &ph, &Stroke { width: 2.2, line_cap: LineCap::Round, ..Stroke::default() }, tf, None);
    }

    // Left & right earcups
    for (cx, rot, is_left) in [(186.0_f32, -8.0_f32, true), (412.0_f32, 8.0_f32, false)] {
        let tf_e = tf.pre_translate(cx, 184.0).pre_rotate(rot);
        fill_round_rect(pm, -18.0, -34.0, 36.0, 68.0, 16.0, shell, Some((ink, 4.2)), tf_e);
        fill_round_rect(pm, if is_left { 6.0 } else { -18.0 }, -28.0, 12.0, 56.0, 6.0, cushion, Some((ink, 3.2)), tf_e);
        let ax = if is_left { -6.0 } else { 6.0 };
        let mut ob = PathBuilder::new();
        ob.push_oval(Rect::from_xywh(ax - 7.5, -18.0, 15.0, 36.0).unwrap());
        if let Some(p) = ob.finish() {
            let mut pa = Paint::default();
            pa.set_color(accent);
            pa.anti_alias = true;
            pm.fill_path(&p, &pa, FillRule::Winding, tf_e, None);
            let mut pi = Paint::default();
            pi.set_color(ink);
            pi.anti_alias = true;
            pm.stroke_path(&p, &pi, &Stroke { width: 2.6, ..Stroke::default() }, tf_e, None);
        }
        let mut gb = PathBuilder::new();
        gb.push_oval(Rect::from_xywh(ax - 2.6, -11.5, 5.2, 15.0).unwrap());
        if let Some(p) = gb.finish() {
            let mut pg = Paint::default();
            pg.set_color(accent_glow);
            pg.anti_alias = true;
            pm.fill_path(&p, &pg, FillRule::Winding, tf_e, None);
        }
    }

    // Mic boom
    let mut mic = PathBuilder::new();
    mic.move_to(180.0, 206.0);
    mic.quad_to(192.0, 238.0, 232.0, 238.0);
    if let Some(p) = mic.finish() {
        let mut pi = Paint::default();
        pi.set_color(ink);
        pi.anti_alias = true;
        pm.stroke_path(&p, &pi, &Stroke { width: 8.5, line_cap: LineCap::Round, ..Stroke::default() }, tf, None);
        let mut ps = Paint::default();
        ps.set_color(shell);
        ps.anti_alias = true;
        pm.stroke_path(&p, &ps, &Stroke { width: 3.8, line_cap: LineCap::Round, ..Stroke::default() }, tf, None);
    }
    let mut mb = PathBuilder::new();
    mb.push_oval(Rect::from_xywh(227.0, 231.8, 18.0, 12.4).unwrap());
    if let Some(p) = mb.finish() {
        let mut pc = Paint::default();
        pc.set_color(cushion);
        pc.anti_alias = true;
        pm.fill_path(&p, &pc, FillRule::Winding, tf, None);
        let mut pi = Paint::default();
        pi.set_color(ink);
        pi.anti_alias = true;
        pm.stroke_path(&p, &pi, &Stroke { width: 3.0, ..Stroke::default() }, tf, None);
    }
    let mut led = PathBuilder::new();
    led.push_circle(240.0, 236.5, 2.1);
    if let Some(p) = led.finish() {
        let mut pg = Paint::default();
        pg.set_color(accent_glow);
        pg.anti_alias = true;
        pm.fill_path(&p, &pg, FillRule::Winding, tf, None);
    }
}

fn draw_hat_vec(pm: &mut Pixmap, kind: &str, tf: Transform) {
    let ink = Color::from_rgba8(0x1B, 0x11, 0x10, 255);
    let mut stroke_ink = Paint::default();
    stroke_ink.set_color(ink);
    stroke_ink.anti_alias = true;

    match kind {
        "beanie" => {
            let mut pom = PathBuilder::new();
            pom.push_circle(299.0, 11.0, 14.0);
            if let Some(p) = pom.finish() {
                let mut pf = Paint::default();
                pf.set_color(Color::from_rgba8(0xF4, 0x8F, 0x5C, 255));
                pf.anti_alias = true;
                pm.fill_path(&p, &pf, FillRule::Winding, tf, None);
                pm.stroke_path(&p, &stroke_ink, &Stroke { width: 4.2, ..Stroke::default() }, tf, None);
            }
            let mut dome = PathBuilder::new();
            dome.move_to(206.0, 82.0);
            dome.cubic_to(208.0, 34.0, 246.0, 16.0, 299.0, 16.0);
            dome.cubic_to(352.0, 16.0, 390.0, 34.0, 392.0, 82.0);
            dome.close();
            if let Some(p) = dome.finish() {
                let mut pf = Paint::default();
                pf.set_color(Color::from_rgba8(0xF0, 0x7C, 0x42, 255));
                pf.anti_alias = true;
                pm.fill_path(&p, &pf, FillRule::Winding, tf, None);
                pm.stroke_path(&p, &stroke_ink, &Stroke { width: 4.6, ..Stroke::default() }, tf, None);
            }
            let mut rib_p = Paint::default();
            rib_p.set_color(Color::from_rgba8(0xC9, 0x59, 0x24, 150));
            rib_p.anti_alias = true;
            for (x0, cx0, cx1, x1) in [
                (244.0_f32, 238.0, 234.0, 234.0),
                (272.0, 268.0, 266.0, 266.0),
                (299.0, 299.0, 299.0, 299.0),
                (326.0, 330.0, 332.0, 332.0),
                (354.0, 360.0, 364.0, 364.0),
            ] {
                let mut rb = PathBuilder::new();
                rb.move_to(x0, 27.0);
                rb.cubic_to(cx0, 44.0, cx1, 62.0, x1, 76.0);
                if let Some(p) = rb.finish() {
                    pm.stroke_path(&p, &rib_p, &Stroke { width: 2.6, line_cap: LineCap::Round, ..Stroke::default() }, tf, None);
                }
            }
            let mut cuff = PathBuilder::new();
            cuff.move_to(198.0, 86.0);
            cuff.cubic_to(198.0, 72.0, 222.0, 68.0, 299.0, 68.0);
            cuff.cubic_to(376.0, 68.0, 400.0, 72.0, 400.0, 86.0);
            cuff.line_to(396.0, 102.0);
            cuff.cubic_to(384.0, 96.0, 214.0, 96.0, 202.0, 102.0);
            cuff.close();
            if let Some(p) = cuff.finish() {
                let mut pf = Paint::default();
                pf.set_color(Color::from_rgba8(0xD9, 0x64, 0x2A, 255));
                pf.anti_alias = true;
                pm.fill_path(&p, &pf, FillRule::Winding, tf, None);
                pm.stroke_path(&p, &stroke_ink, &Stroke { width: 4.6, ..Stroke::default() }, tf, None);
            }
        }
        "crown" => {
            let tf_c = tf.pre_translate(299.0, 44.0).pre_rotate(-6.0);
            let mut cb = PathBuilder::new();
            cb.move_to(-54.0, 18.0);
            cb.line_to(-62.0, -26.0);
            cb.line_to(-26.0, 0.0);
            cb.line_to(0.0, -38.0);
            cb.line_to(26.0, 0.0);
            cb.line_to(62.0, -26.0);
            cb.line_to(54.0, 18.0);
            cb.cubic_to(36.0, 26.0, -36.0, 26.0, -54.0, 18.0);
            cb.close();
            if let Some(p) = cb.finish() {
                let mut pf = Paint::default();
                pf.set_color(Color::from_rgba8(0xF7, 0xC2, 0x3B, 255));
                pf.anti_alias = true;
                pm.fill_path(&p, &pf, FillRule::Winding, tf_c, None);
                pm.stroke_path(&p, &stroke_ink, &Stroke { width: 4.6, ..Stroke::default() }, tf_c, None);
            }
            let mut band = PathBuilder::new();
            band.move_to(-52.0, 10.0);
            band.cubic_to(-30.0, 17.0, 30.0, 17.0, 52.0, 10.0);
            band.line_to(54.0, 19.0);
            band.cubic_to(32.0, 26.0, -32.0, 26.0, -54.0, 19.0);
            band.close();
            if let Some(p) = band.finish() {
                let mut pf = Paint::default();
                pf.set_color(Color::from_rgba8(0xD9, 0x8B, 0x14, 255));
                pf.anti_alias = true;
                pm.fill_path(&p, &pf, FillRule::Winding, tf_c, None);
                pm.stroke_path(&p, &stroke_ink, &Stroke { width: 3.2, ..Stroke::default() }, tf_c, None);
            }
            for (ox, oy, r) in [(-62.0_f32, -28.0_f32, 6.5_f32), (0.0, -40.0, 7.5), (62.0, -28.0, 6.5)] {
                let mut ob = PathBuilder::new();
                ob.push_circle(ox, oy, r);
                if let Some(p) = ob.finish() {
                    let mut pf = Paint::default();
                    pf.set_color(Color::from_rgba8(0xFF, 0xE0, 0x7D, 255));
                    pf.anti_alias = true;
                    pm.fill_path(&p, &pf, FillRule::Winding, tf_c, None);
                    pm.stroke_path(&p, &stroke_ink, &Stroke { width: 3.2, ..Stroke::default() }, tf_c, None);
                }
            }
            for (jx, jy, r, col) in [
                (-24.0_f32, 14.0_f32, 5.0_f32, Color::from_rgba8(0xE6, 0x5A, 0x4F, 255)),
                (0.0, 15.0, 5.8, Color::from_rgba8(0x4F, 0xB2, 0x8D, 255)),
                (24.0, 14.0, 5.0, Color::from_rgba8(0x4C, 0x93, 0xE8, 255)),
            ] {
                let mut jb = PathBuilder::new();
                jb.push_circle(jx, jy, r);
                if let Some(p) = jb.finish() {
                    let mut pf = Paint::default();
                    pf.set_color(col);
                    pf.anti_alias = true;
                    pm.fill_path(&p, &pf, FillRule::Winding, tf_c, None);
                    pm.stroke_path(&p, &stroke_ink, &Stroke { width: 2.2, ..Stroke::default() }, tf_c, None);
                }
            }
        }
        "catears" => {
            let mut hb = PathBuilder::new();
            hb.move_to(214.0, 76.0);
            hb.cubic_to(236.0, 36.0, 362.0, 36.0, 384.0, 76.0);
            if let Some(p) = hb.finish() {
                pm.stroke_path(&p, &stroke_ink, &Stroke { width: 11.0, line_cap: LineCap::Round, ..Stroke::default() }, tf, None);
                let mut ps = Paint::default();
                ps.set_color(Color::from_rgba8(0x2C, 0x30, 0x34, 255));
                ps.anti_alias = true;
                pm.stroke_path(&p, &ps, &Stroke { width: 5.5, line_cap: LineCap::Round, ..Stroke::default() }, tf, None);
            }
            for (ex, rot) in [(230.0_f32, -20.0_f32), (368.0_f32, 20.0_f32)] {
                let tf_e = tf.pre_translate(ex, 44.0).pre_rotate(rot);
                let mut outer = PathBuilder::new();
                outer.move_to(-30.0, 22.0);
                outer.line_to(-4.0, -32.0);
                outer.quad_to(2.0, -40.0, 8.0, -30.0);
                outer.line_to(28.0, 20.0);
                outer.cubic_to(12.0, 26.0, -14.0, 27.0, -30.0, 22.0);
                outer.close();
                if let Some(p) = outer.finish() {
                    let mut pf = Paint::default();
                    pf.set_color(Color::from_rgba8(0x2C, 0x30, 0x34, 255));
                    pf.anti_alias = true;
                    pm.fill_path(&p, &pf, FillRule::Winding, tf_e, None);
                    pm.stroke_path(&p, &stroke_ink, &Stroke { width: 4.6, ..Stroke::default() }, tf_e, None);
                }
                let mut inner = PathBuilder::new();
                inner.move_to(-16.0, 16.0);
                inner.line_to(0.0, -18.0);
                inner.line_to(15.0, 15.0);
                inner.cubic_to(5.0, 18.0, -6.0, 18.0, -16.0, 16.0);
                inner.close();
                if let Some(p) = inner.finish() {
                    let mut pf = Paint::default();
                    pf.set_color(Color::from_rgba8(0xF7, 0xA7, 0xB8, 255));
                    pf.anti_alias = true;
                    pm.fill_path(&p, &pf, FillRule::Winding, tf_e, None);
                    pm.stroke_path(&p, &stroke_ink, &Stroke { width: 2.4, ..Stroke::default() }, tf_e, None);
                }
            }
        }
        _ => {}
    }
}

fn draw_hammer_and_paw(
    pm: &mut Pixmap,
    hammer_pm: &Pixmap,
    rot_deg: f32,
    flip_x: bool,
    tf_base: Transform,
) {
    let tf_grip = tf_base
        .pre_rotate(rot_deg)
        .pre_scale(if flip_x { -1.0 } else { 1.0 }, 1.0);
    let tf_paw = tf_grip.pre_scale(1.30, 1.30);
    let skin = Color::from_rgba8(0xFC, 0xC7, 0x9A, 255);
    let ink = Color::from_rgba8(0x1B, 0x11, 0x10, 255);
    let wrist = Color::from_rgba8(0x2B, 0x21, 0x22, 255);
    let wrist_hi = Color::from_rgba8(0x4F, 0x40, 0x42, 255);

    let mut sb = PathBuilder::new();
    sb.push_oval(Rect::from_xywh(-22.0, 10.0, 48.0, 17.0).unwrap());
    if let Some(p) = sb.finish() {
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(27, 17, 16, 48));
        paint.anti_alias = true;
        pm.fill_path(&p, &paint, FillRule::Winding, tf_grip, None);
    }

    let mut bp = PathBuilder::new();
    bp.push_oval(Rect::from_xywh(-6.0 - 15.5, -1.0 - 12.5, 31.0, 25.0).unwrap());
    if let Some(p) = bp.finish() {
        let mut fill_p = Paint::default();
        fill_p.set_color(skin);
        fill_p.anti_alias = true;
        pm.fill_path(&p, &fill_p, FillRule::Winding, tf_paw, None);
        let mut stroke_p = Paint::default();
        stroke_p.set_color(ink);
        stroke_p.anti_alias = true;
        pm.stroke_path(&p, &stroke_p, &Stroke { width: 3.4, ..Stroke::default() }, tf_paw, None);
    }

    let tf_hammer = tf_grip
        .pre_scale(HAMMER_SCALE, HAMMER_SCALE)
        .pre_translate(-HAMMER_GRIP_X, -HAMMER_GRIP_Y);
    let pp = PixmapPaint {
        opacity: 1.0,
        blend_mode: BlendMode::SourceOver,
        quality: FilterQuality::Bilinear,
    };
    pm.draw_pixmap(0, 0, hammer_pm.as_ref(), &pp, tf_hammer, None);

    fill_round_rect(pm, -5.5, -10.0, 18.5, 19.0, 7.0, skin, Some((ink, 3.4)), tf_paw);
    for cy in [-3.5_f32, 3.0] {
        let mut fb = PathBuilder::new();
        fb.move_to(1.0, cy);
        fb.line_to(10.0, cy);
        if let Some(p) = fb.finish() {
            let mut fp = Paint::default();
            fp.set_color(ink);
            fp.anti_alias = true;
            let st = Stroke { width: 2.4, line_cap: LineCap::Round, ..Stroke::default() };
            pm.stroke_path(&p, &fp, &st, tf_paw, None);
        }
    }
    fill_round_rect(pm, -18.0, 3.0, 22.0, 13.5, 6.0, wrist, Some((ink, 3.4)), tf_paw);
    let mut hb = PathBuilder::new();
    hb.move_to(-12.0, 7.0);
    hb.line_to(-2.0, 7.0);
    if let Some(p) = hb.finish() {
        let mut hp = Paint::default();
        hp.set_color(wrist_hi);
        hp.anti_alias = true;
        let st = Stroke { width: 2.2, line_cap: LineCap::Round, ..Stroke::default() };
        pm.stroke_path(&p, &hp, &st, tf_paw, None);
    }
}

fn draw_hammer_sparks(pm: &mut Pixmap, alpha: f32, tf: Transform) {
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    if a <= 4 {
        return;
    }
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(0x5E, 0x3A, 0x2A, a));
    paint.anti_alias = true;

    for (ang_deg, r_in, r_out, hw) in [
        (62.0_f32, 26.0_f32, 42.0_f32, 6.8_f32),
        (92.0, 26.0, 44.0, 7.6),
        (122.0, 26.0, 40.0, 6.4),
    ] {
        let rad = ang_deg.to_radians();
        let ux = rad.sin();
        let uy = -rad.cos();
        let px = rad.cos();
        let py = rad.sin();
        let w0 = hw * 0.35;
        let w1 = hw;
        let mut pb = PathBuilder::new();
        pb.move_to(ux * r_in - px * w0, uy * r_in - py * w0);
        pb.line_to(ux * r_out - px * w1, uy * r_out - py * w1);
        pb.line_to(ux * r_out + px * w1, uy * r_out + py * w1);
        pb.line_to(ux * r_in + px * w0, uy * r_in + py * w0);
        pb.close();
        if let Some(p) = pb.finish() {
            pm.fill_path(&p, &paint, FillRule::Winding, tf, None);
        }
    }
}

impl VCamRenderer {
    pub fn new(w: u32, h: u32) -> Self {
        let keymap: DeskKeymap =
            serde_json::from_str(DESK_KEYMAP_JSON).expect("desk-keymap.json invalid");
        let mouse_sheet = decode_png(MOUSE_ATLAS_PNG);
        let mw = keymap.mouse_meta.out_frame_w;
        let mh = keymap.mouse_meta.out_frame_h;
        let m0 = rgba_to_premul_pixmap(&image::imageops::crop_imm(&mouse_sheet, 0, 0, mw, mh).to_image());
        let m1 = rgba_to_premul_pixmap(&image::imageops::crop_imm(&mouse_sheet, mw, 0, mw, mh).to_image());
        let m2 = rgba_to_premul_pixmap(&image::imageops::crop_imm(&mouse_sheet, mw * 2, 0, mw, mh).to_image());
        let m3 = rgba_to_premul_pixmap(&image::imageops::crop_imm(&mouse_sheet, mw * 3, 0, mw, mh).to_image());

        Self {
            cool_normal: decode_png(COOL_NORMAL_PNG),
            cool_kaget: decode_png(COOL_KAGET_PNG),
            cool_ketawa: decode_png(COOL_KETAWA_PNG),
            cool_ketiban: decode_png(COOL_KETIBAN_PNG),
            mouse_frames: [m0, m1, m2, m3],
            mouse_meta: keymap.mouse_meta.clone(),
            hammer_pm: rgba_to_premul_pixmap(&decode_png(HAMMER_PNG)),
            keymap,
            modes: [None, None, None, None],
            cool_tracker: CoolExprTracker::default(),
            hammer_tracker: HammerTracker::default(),
            cached_bg_path: String::new(),
            cached_bg_size: (0, 0),
            cached_bg_rgba: None,
            cached_acc_path: String::new(),
            cached_acc_img: None,
            cached_desk_key: None,
            cached_desk_y: 0,
            cached_desk_pm: None,
            cached_cool_size: (0, 0),
            cached_cool_imgs: None,
            pixmap: Pixmap::new(w, h).expect("pixmap alloc"),
            bgr24: vec![0u8; (w * h * 3) as usize],
            last_state_key: None,
        }
    }

    fn ensure_mode_loaded(&mut self, mode: DeskMode) {
        let idx = mode as usize;
        if self.modes[idx].is_some() {
            return;
        }
        let loaded = match mode {
            DeskMode::LeftUpright => load_mode_assets(
                DESK_TILTED_LU_PNG,
                KEYS_TILTED_LU_PNG,
                &self.keymap.tilted_variants["left-upright"],
            ),
            DeskMode::LeftInverted => load_mode_assets(
                DESK_TILTED_LI_PNG,
                KEYS_TILTED_LI_PNG,
                &self.keymap.tilted_variants["left-inverted"],
            ),
            DeskMode::RightUpright => load_mode_assets(
                DESK_TILTED_RU_PNG,
                KEYS_TILTED_RU_PNG,
                &self.keymap.tilted_variants["right-upright"],
            ),
            DeskMode::RightInverted => load_mode_assets(
                DESK_TILTED_RI_PNG,
                KEYS_TILTED_RI_PNG,
                &self.keymap.tilted_variants["right-inverted"],
            ),
        };
        self.modes[idx] = Some(loaded);
    }

    fn ensure_desk_cache(
        &mut self,
        w: u32,
        h: u32,
        draw_w: f32,
        draw_h: f32,
        ox: f32,
        oy: f32,
        mode: DeskMode,
        mirror: bool,
    ) {
        let m_idx = mode as u8;
        let key = (w, h, m_idx, mirror);
        if self.cached_desk_key == Some(key) && self.cached_desk_pm.is_some() {
            return;
        }
        self.ensure_mode_loaded(mode);
        let src = &self.modes[m_idx as usize].as_ref().unwrap().desk;
        let rw = draw_w.round().max(1.0) as u32;
        let rh = draw_h.round().max(1.0) as u32;
        let resized = image::imageops::resize(src, rw, rh, FilterType::CatmullRom);

        let mut pm = Pixmap::new(w, h).expect("desk cache alloc");
        let dst = pm.data_mut();
        let ox_i = ox.round() as i32;
        let oy_i = oy.round() as i32;
        let raw = resized.as_raw();
        let mut y_min = h;

        for y in 0..rh {
            let dy = oy_i + y as i32;
            if dy < 0 || dy >= h as i32 {
                continue;
            }
            let srow = (y * rw) as usize;
            let drow = (dy as u32 * w) as usize;
            let mut row_has_px = false;
            for x in 0..rw {
                let sx = if mirror { rw - 1 - x } else { x };
                let dx = ox_i + x as i32;
                if dx < 0 || dx >= w as i32 {
                    continue;
                }
                let sidx = (srow + sx as usize) * 4;
                let a = raw[sidx + 3];
                if a == 0 {
                    continue;
                }
                row_has_px = true;
                let af = a as f32 / 255.0;
                let didx = (drow + dx as usize) * 4;
                dst[didx] = (raw[sidx] as f32 * af).round().min(255.0) as u8;
                dst[didx + 1] = (raw[sidx + 1] as f32 * af).round().min(255.0) as u8;
                dst[didx + 2] = (raw[sidx + 2] as f32 * af).round().min(255.0) as u8;
                dst[didx + 3] = a;
            }
            if row_has_px && (dy as u32) < y_min {
                y_min = dy as u32;
            }
        }

        let crop_h = h.saturating_sub(y_min).max(1);
        let stride = (w * 4) as usize;
        let mut cropped = Pixmap::new(w, crop_h).expect("desk crop alloc");
        if y_min < h {
            cropped
                .data_mut()
                .copy_from_slice(&pm.data()[(y_min as usize * stride)..]);
        }

        self.cached_desk_key = Some(key);
        self.cached_desk_y = y_min as i32;
        self.cached_desk_pm = Some(cropped);
    }

    fn ensure_custom_acc(&mut self, path: &str) {
        if self.cached_acc_path == path {
            return;
        }
        self.cached_acc_path = path.to_string();
        self.cached_acc_img = None;
        if path.is_empty() {
            return;
        }
        if let Ok(img) = image::open(path) {
            self.cached_acc_img = Some(img.into_rgba8());
        }
    }

    fn ensure_bg_image(&mut self, path: &str, w: u32, h: u32) {
        if self.cached_bg_path == path && self.cached_bg_size == (w, h) {
            return;
        }
        self.cached_bg_path = path.to_string();
        self.cached_bg_size = (w, h);
        self.cached_bg_rgba = None;
        if path.is_empty() {
            return;
        }
        if let Ok(img) = image::open(path) {
            let rgba = img.into_rgba8();
            let sw = rgba.width();
            let sh = rgba.height();
            if sw > 0 && sh > 0 {
                let src_asp = sw as f32 / sh as f32;
                let dst_asp = w as f32 / h as f32;
                let (cw, ch, ox, oy) = if src_asp > dst_asp {
                    let cw = ((sh as f32) * dst_asp) as u32;
                    (cw.max(1), sh, (sw - cw) / 2, 0)
                } else {
                    let ch = ((sw as f32) / dst_asp) as u32;
                    (sw, ch.max(1), 0, (sh - ch) / 2)
                };
                let cropped = image::imageops::crop_imm(&rgba, ox, oy, cw, ch).to_image();
                let resized = image::imageops::resize(&cropped, w, h, FilterType::Triangle);
                self.cached_bg_rgba = Some(resized.into_raw());
            }
        }
    }

    pub fn render_if_changed(
        &mut self,
        cfg: &AppSettings,
        key_mask: u16,
        mouse_btn: u8,
        nx: f32,
        ny: f32,
    ) -> bool {
        let w = cfg.vcam_width;
        let h = cfg.vcam_height;
        if self.pixmap.width() != w || self.pixmap.height() != h {
            self.pixmap = Pixmap::new(w, h).expect("pixmap resize");
            self.bgr24.resize((w * h * 3) as usize, 0);
            self.last_state_key = None;
        }

        let now = Instant::now();
        let (cool_expr, shake_dx, shake_dy) = self.cool_tracker.update_with_shake_at(key_mask, now);

        let mode = DeskMode::from_cfg(cfg);
        self.ensure_mode_loaded(mode);
        let flip_hammer = mode.flip_hammer();
        let uses_hammer = cfg.tap_style != "hand" && cool_expr != CoolExpr::Ketiban;
        let mode_targets = &self.modes[mode as usize].as_ref().unwrap().targets;
        let hammer_q = if uses_hammer {
            self.hammer_tracker
                .update_with_target(key_mask, cfg.animation_speed, mode, now, |bit| {
                    mode_targets
                        .iter()
                        .find(|(b, _, _)| *b == bit)
                        .map(|&(_, x, y)| (x, y))
                        .unwrap_or((220.0, 340.0))
                })
        } else {
            self.hammer_tracker.reset_for_mode(mode);
            (0, 0, 0, 0)
        };

        let mx_q = (nx * 100.0).round() as i16;
        let my_q = (ny * 100.0).round() as i16;
        let shake_q = (
            (shake_dx * 10.0).round() as i16,
            (shake_dy * 10.0).round() as i16,
        );
        let cfg_key = format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            cfg.tap_style,
            mode.keymap_tag(),
            cfg.mirror_character,
            cfg.character_opacity,
            cfg.vcam_bg_mode,
            cfg.vcam_bg_color,
            cfg.vcam_bg_image,
            cfg.acc_hat,
            cfg.acc_headset,
            cfg.acc_custom_path,
            cfg.acc_custom_x,
            cfg.acc_custom_y,
            cfg.acc_custom_scale,
            cfg.acc_custom_layer,
            format!("{w}x{h}")
        );
        let skey = (
            key_mask,
            mouse_btn,
            mx_q,
            my_q,
            cool_expr as u8,
            shake_q,
            hammer_q,
            cfg_key,
        );
        if self.last_state_key.as_ref() == Some(&skey) {
            return false;
        }
        self.last_state_key = Some(skey);

        // 1. Background
        if cfg.vcam_bg_mode == "image" && !cfg.vcam_bg_image.is_empty() {
            self.ensure_bg_image(&cfg.vcam_bg_image, w, h);
        }
        if cfg.vcam_bg_mode == "image" {
            if let Some(bg) = &self.cached_bg_rgba {
                self.pixmap.data_mut().copy_from_slice(bg);
            } else {
                self.pixmap.fill(Color::from_rgba8(0x00, 0xB1, 0x40, 255));
            }
        } else if cfg.vcam_bg_mode == "solid" {
            let (r, g, b) = parse_hex_rgb(&cfg.vcam_bg_color);
            self.pixmap.fill(Color::from_rgba8(r, g, b, 255));
        } else {
            self.pixmap.fill(Color::from_rgba8(0x00, 0xB1, 0x40, 255));
        }

        // Bold enlarged framing filling frame width comfortably (zero edge clipping)
        let scale = (w as f32 / 592.0).min((h as f32 * 0.88) / SCENE_H);
        let draw_w = SCENE_W * scale;
        let draw_h = SCENE_H * scale;
        let ox = (w as f32 - draw_w) * 0.5;
        let oy = h as f32 - draw_h - (h as f32 * 0.015).min(14.0);

        let opacity = (cfg.character_opacity as f32 / 100.0).clamp(0.25, 1.0);
        let hammer_impact_bounce = uses_hammer && self.hammer_tracker.spark_alpha > 0.45;
        let bounce = if key_mask != 0 || mouse_btn != 0 || hammer_impact_bounce {
            -3.0
        } else {
            0.0
        };

        // 2. Sharp CatmullRom-cached Cool character behind beveled cream desk (zero pixelation!)
        let bw = (draw_w * 0.64).round().max(1.0) as u32;
        let bh = (bw as f32 * (self.cool_normal.height() as f32 / self.cool_normal.width() as f32))
            .round()
            .max(1.0) as u32;
        if self.cached_cool_size != (bw, bh) || self.cached_cool_imgs.is_none() {
            self.cached_cool_imgs = Some([
                image::imageops::resize(&self.cool_normal, bw, bh, FilterType::CatmullRom),
                image::imageops::resize(&self.cool_kaget, bw, bh, FilterType::CatmullRom),
                image::imageops::resize(&self.cool_ketawa, bw, bh, FilterType::CatmullRom),
                image::imageops::resize(&self.cool_ketiban, bw, bh, FilterType::CatmullRom),
            ]);
            self.cached_cool_size = (bw, bh);
        }
        let cool_idx = match cool_expr {
            CoolExpr::Normal => 0,
            CoolExpr::Kaget => 1,
            CoolExpr::Ketawa => 2,
            CoolExpr::Ketiban => 3,
        };
        let sx_flip = if cfg.mirror_character { -1.0 } else { 1.0 };
        let bx = ox + draw_w * 0.18 + shake_dx * sx_flip * scale;
        let by = oy + draw_h * -0.005 + (bounce + shake_dy) * scale;
        self.ensure_custom_acc(&cfg.acc_custom_path);
        let custom_draw_info = self.cached_acc_img.as_ref().map(|img| {
            let tw = 140.0 * (cfg.acc_custom_scale as f32 / 100.0) * scale;
            let th = tw * (img.height() as f32 / img.width().max(1) as f32);
            let cx_scene = 300.0 + cfg.acc_custom_x as f32;
            let cy_scene = 110.0 + cfg.acc_custom_y as f32;
            let dx = if cfg.mirror_character {
                ox + draw_w - cx_scene * scale - tw * 0.5 + shake_dx * sx_flip * scale
            } else {
                ox + cx_scene * scale - tw * 0.5 + shake_dx * scale
            };
            let dy = oy + cy_scene * scale - th * 0.5 + (bounce + shake_dy) * scale;
            (img.clone(), dx, dy, tw.round().max(1.0) as u32, th.round().max(1.0) as u32)
        });
        if cfg.acc_custom_layer == "back" {
            if let Some((ref img, dx, dy, tw, th)) = custom_draw_info {
                let rz = image::imageops::resize(img, tw, th, FilterType::CatmullRom);
                blit_rgba_exact(&mut self.pixmap, &rz, dx, dy, cfg.mirror_character, opacity);
            }
        }

        let cool_img = &self.cached_cool_imgs.as_ref().unwrap()[cool_idx];
        blit_rgba_exact(&mut self.pixmap, cool_img, bx, by, cfg.mirror_character, opacity);

        let tf_scene = if cfg.mirror_character {
            Transform::from_translate(ox + draw_w, oy).pre_scale(-scale, scale)
        } else {
            Transform::from_translate(ox, oy).pre_scale(scale, scale)
        };

        // 2b. Crisp vector headset & hat locked to Cool's head bounce/shake (hat auto-hides on Ketiban)
        let tf_head = tf_scene.pre_translate(shake_dx, bounce + shake_dy);
        draw_headset_vec(&mut self.pixmap, &cfg.acc_headset, tf_head);
        if cool_expr != CoolExpr::Ketiban {
            draw_hat_vec(&mut self.pixmap, &cfg.acc_hat, tf_head);
        }

        // 3. Cached supersampled beveled cream desk + compact 15-key keyboard
        self.ensure_desk_cache(w, h, draw_w, draw_h, ox, oy, mode, cfg.mirror_character);
        if let Some(desk_pm) = &self.cached_desk_pm {
            self.pixmap.draw_pixmap(
                0,
                self.cached_desk_y,
                desk_pm.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }

        let m_assets = self.modes[mode as usize].as_ref().unwrap();

        // 4. Active pressed keycap overlays (0-2 blits/frame)
        let pp = PixmapPaint {
            opacity: 1.0,
            blend_mode: BlendMode::SourceOver,
            quality: FilterQuality::Bilinear,
        };
        for ov in &m_assets.overlays {
            if (key_mask & ov.bit) != 0 {
                let sx = ov.dw / ov.pm.width() as f32;
                let sy = ov.dh / ov.pm.height() as f32;
                let tf_ov = tf_scene.pre_translate(ov.dx, ov.dy).pre_scale(sx, sy);
                self.pixmap.draw_pixmap(0, 0, ov.pm.as_ref(), &pp, tf_ov, None);
            }
        }

        let hom = &m_assets.homography;
        let base_m = m_assets.mouse_uv;
        let sx_m = if cfg.mirror_character { -1.0 } else { 1.0 };
        let mx = nx.clamp(-1.0, 1.0) * 15.0 * sx_m;
        let my = ny.clamp(-1.0, 1.0) * 7.0;

        // 5. Big exposed-button mouse sprite
        let (mfx, mfy, mang, msx, msy) = project_frame_h(hom, base_m[0] + mx, base_m[1] + my);
        let mm = &self.mouse_meta;
        let m_pm = &self.mouse_frames[(mouse_btn & 3) as usize];
        let tf_mouse = tf_scene
            .pre_translate(mfx, mfy)
            .pre_rotate(mang)
            .pre_scale(msx, msy)
            .pre_translate(-mm.pivot_x, -mm.pivot_y)
            .pre_scale(mm.frame_w / mm.out_frame_w as f32, mm.frame_h / mm.out_frame_h as f32);
        self.pixmap.draw_pixmap(0, 0, m_pm.as_ref(), &pp, tf_mouse, None);

        // 6. Bold dark-wristed floating paws + heroic hammer
        let active_bit = (0..16u16)
            .find(|&i| (key_mask & (1 << i)) != 0)
            .map(|i| 1u16 << i);
        let pressed = active_bit.is_some();
        let (px, py, prot) = if let Some(b) = active_bit {
            let (tx, ty) = m_assets
                .targets
                .iter()
                .find(|(tb, _, _)| *tb == b)
                .map(|&(_, x, y)| (x, y + 2.0))
                .unwrap_or((192.0, 340.0));
            (tx, ty, rot_for_key_bit(b, flip_hammer))
        } else {
            let s_pos = m_assets
                .targets
                .iter()
                .find(|(tb, _, _)| *tb == (1 << 2))
                .map(|&(_, x, y)| (x, y))
                .unwrap_or((192.0, 339.0));
            (s_pos.0, s_pos.1, if flip_hammer { 2.0 } else { -2.0 })
        };

        if !uses_hammer {
            let tf_tpaw = tf_scene.pre_translate(px, py);
            draw_paw(&mut self.pixmap, prot, pressed, 1.20, tf_tpaw);
        }

        let rdown = (mouse_btn & 3) != 0;
        let (rfx, rfy, rang, rsx, rsy) = project_frame_h(hom, base_m[0] + mx, base_m[1] - 25.0 + my);
        let tf_mpaw = tf_scene
            .pre_translate(rfx, rfy + if rdown { 6.0 * rsy } else { 0.0 })
            .pre_rotate(rang)
            .pre_scale(rsx * if rdown { 1.03 } else { 1.0 }, rsy * if rdown { 0.94 } else { 1.0 });
        draw_paw(
            &mut self.pixmap,
            if rdown { -4.0 } else { mx * 0.22 },
            rdown,
            1.08,
            tf_mpaw,
        );

        if uses_hammer {
            let tf_h = tf_scene.pre_translate(self.hammer_tracker.gx, self.hammer_tracker.gy);
            draw_hammer_and_paw(&mut self.pixmap, &self.hammer_pm, self.hammer_tracker.rot, flip_hammer, tf_h);

            if self.hammer_tracker.spark_alpha > 0.02 {
                let tf_s = tf_scene.pre_translate(self.hammer_tracker.spark_x, self.hammer_tracker.spark_y);
                draw_hammer_sparks(&mut self.pixmap, self.hammer_tracker.spark_alpha, tf_s);
            }
        }

        if cfg.acc_custom_layer != "back" {
            if let Some((ref img, dx, dy, tw, th)) = custom_draw_info {
                let rz = image::imageops::resize(img, tw, th, FilterType::CatmullRom);
                blit_rgba_exact(&mut self.pixmap, &rz, dx, dy, cfg.mirror_character, opacity);
            }
        }

        // 7. Convert RGBA premul -> bottom-up BGR24 for DirectShow MEDIASUBTYPE_RGB24
        let src = self.pixmap.data();
        let row_bytes = (w * 3) as usize;
        for y in 0..h as usize {
            let src_row = &src[y * (w as usize) * 4..(y + 1) * (w as usize) * 4];
            let dst_y = (h as usize - 1) - y;
            let dst_row = &mut self.bgr24[dst_y * row_bytes..(dst_y + 1) * row_bytes];
            for x in 0..w as usize {
                let r = src_row[x * 4];
                let g = src_row[x * 4 + 1];
                let b = src_row[x * 4 + 2];
                dst_row[x * 3] = b;
                dst_row[x * 3 + 1] = g;
                dst_row[x * 3 + 2] = r;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cool_expression_tracker_rules() {
        let mut t = CoolExprTracker::default();
        let t0 = Instant::now();
        assert_eq!(t.update_at(0, t0), CoolExpr::Normal);
        assert_eq!(t.update_at(1 << 0, t0), CoolExpr::Kaget);
        assert_eq!(t.update_at(0, t0 + Duration::from_millis(10)), CoolExpr::Kaget);
        assert_eq!(t.update_at(0, t0 + Duration::from_millis(450)), CoolExpr::Kaget);
        assert_eq!(t.update_at(0, t0 + Duration::from_millis(520)), CoolExpr::Normal);
        assert_eq!(t.update_at(1 << 1, t0 + Duration::from_millis(600)), CoolExpr::Kaget);
        assert_eq!(t.update_at((1 << 1) | (1 << 3), t0 + Duration::from_millis(650)), CoolExpr::Ketawa);
        assert_eq!(t.update_at(1 << 1, t0 + Duration::from_millis(700)), CoolExpr::Kaget);
    }

    #[test]
    fn cool_ketiban_space_rules_min_duration_override_and_shake() {
        let mut t = CoolExprTracker::default();
        let t0 = Instant::now();
        let (e0, dx0, _) = t.update_with_shake_at(BIT_SPACE, t0);
        assert_eq!(e0, CoolExpr::Ketiban);
        assert!(dx0.abs() > 1.0);
        assert_eq!(t.update_at(0, t0 + Duration::from_millis(30)), CoolExpr::Ketiban);
        assert_eq!(t.update_at(0, t0 + Duration::from_millis(550)), CoolExpr::Ketiban);
        assert_eq!(t.update_at(0, t0 + Duration::from_millis(680)), CoolExpr::Ketiban);
        let (e_done, dx_done, _) = t.update_with_shake_at(0, t0 + Duration::from_millis(720));
        assert_eq!(e_done, CoolExpr::Normal);
        assert_eq!(dx_done, 0.0);
    }

    #[test]
    fn tilted_compact_keymap_has_exact_15_keys_and_mirrored_geometry() {
        let km: DeskKeymap = serde_json::from_str(DESK_KEYMAP_JSON).unwrap();
        for tag in ["left-upright", "left-inverted", "right-upright", "right-inverted"] {
            let entry = &km.tilted_variants[tag];
            assert_eq!(entry.keys.len(), 16, "expected exact 15 keys + other in {tag}");
            for k in ["1", "2", "3", "4", "W", "A", "S", "D", "Shift", "Z", "X", "C", "Ctrl", "AltL", "Space", "other"] {
                assert_eq!(entry.keys[k].polygon.len(), 4, "missing polygon {tag}.{k}");
            }
        }
        let lu = &km.tilted_variants["left-upright"];
        assert!(lu.keys["2"].cy < lu.keys["W"].cy);
        assert!(lu.keys["1"].cx < lu.keys["W"].cx);
        assert!(lu.keys["W"].cx < lu.keys["3"].cx);
        assert!(lu.keys["D"].cx < lu.keys["4"].cx);
        assert!(lu.keys["1"].cy < lu.keys["Space"].cy);
        assert!(lu.keys["1"].cx < lu.keys["4"].cx);
        for inv_tag in ["left-inverted", "right-inverted"] {
            let inv = &km.tilted_variants[inv_tag];
            assert!(inv.keys["2"].cy > inv.keys["W"].cy);
            assert!(inv.keys["1"].cx > inv.keys["W"].cx);
            assert!(inv.keys["W"].cx > inv.keys["3"].cx);
            assert!(inv.keys["D"].cx > inv.keys["4"].cx);
            assert!(inv.keys["W"].cy > inv.keys["S"].cy);
            assert!(inv.keys["S"].cy > inv.keys["X"].cy);
            assert!(inv.keys["X"].cy > inv.keys["Space"].cy);
            assert!(inv.keys["1"].cx > inv.keys["4"].cx);
            assert!(inv.keys["A"].cx > inv.keys["D"].cx);
        }
        let ru = &km.tilted_variants["right-upright"];
        assert!(ru.keys["S"].cx > lu.keys["S"].cx);
        assert!(ru.mouse_uv.unwrap()[0] < lu.mouse_uv.unwrap()[0]);
    }

    #[test]
    fn all_4_tilted_modes_render_distinct_chroma_frames() {
        let mut r = VCamRenderer::new(720, 1280);
        let configs = [
            AppSettings { keycap_label_dir: "upright".into(), keyboard_side: "left".into(), ..AppSettings::default() },
            AppSettings { keycap_label_dir: "inverted".into(), keyboard_side: "left".into(), ..AppSettings::default() },
            AppSettings { keycap_label_dir: "upright".into(), keyboard_side: "right".into(), ..AppSettings::default() },
            AppSettings { keycap_label_dir: "inverted".into(), keyboard_side: "right".into(), ..AppSettings::default() },
        ];
        let mut frames = Vec::new();
        for (i, cfg) in configs.iter().enumerate() {
            assert!(r.render_if_changed(cfg, 0, 0, 0.0, 0.0), "mode {i} did not render");
            let top_idx = (1280 - 1) * 720 * 3;
            assert_eq!(&r.bgr24[top_idx..top_idx + 3], &[0x40, 0xB1, 0x00]);
            frames.push(r.bgr24.clone());
        }
        assert!(!r.render_if_changed(&configs[3], 0, 0, 0.0, 0.0));
        for i in 0..frames.len() {
            for j in (i + 1)..frames.len() {
                assert_ne!(frames[i], frames[j], "modes {i} and {j} produced identical frames");
            }
        }
    }

    #[test]
    fn hammer_tracker_lift_strike_bounce_and_idle() {
        let mut h = HammerTracker::default();
        let t0 = Instant::now();
        let (ix, iy, ir) = DeskMode::LeftUpright.idle_hammer();
        assert!(h.settled);
        assert_eq!(h.rot, ir);
        h.update_at(1 << 0, 1.0, t0);
        assert!(!h.settled);
        h.update_at(1 << 0, 1.0, t0 + Duration::from_millis(35));
        assert!(h.rot > 10.0 && h.spark_alpha > 0.8);
        let mut t = t0 + Duration::from_millis(233);
        for _ in 0..25 {
            h.update_at(0, 1.0, t);
            t += Duration::from_millis(33);
        }
        assert!(h.settled);
        assert_eq!((h.gx, h.gy, h.rot), (ix, iy, ir));
    }
}
