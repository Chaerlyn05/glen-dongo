import "./styles.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  NONE_THUMB_SVG,
  getAccItemsBySlot,
  getAccLabel,
  type AccSlot,
} from "./accessories";
import {
  BongoStage,
  type KeyStateEvent,
  type MouseMoveEvent,
  type MouseStateEvent,
} from "./bongo-stage";
import {
  ICONS,
  type AccCustomLayer,
  type AccExtra,
  type AccGlasses,
  type AccHat,
  type AccHeadset,
  type AccMask,
  type AccWings,
  type AppSettings,
  type KeycapLabelDir,
  type KeyboardSide,
  type NavTab,
  type RuntimeStatus,
  type TapStyle,
  type VcamBgMode,
  type VcamStatus,
} from "./types";

const root = document.getElementById("root")!;

const DEFAULT_SETTINGS: AppSettings = {
  tap_style: "hammer",
  keycap_label_dir: "upright",
  keyboard_side: "left",
  animation_speed: 1.0,
  character_opacity: 100,
  react_keyboard: true,
  react_mouse: true,
  close_to_tray: false,
  mirror_character: false,
  theme: "light",
  accent_color: "#F07C42",
  vcam_bg_mode: "chroma",
  vcam_bg_color: "#00B140",
  vcam_bg_image: "",
  vcam_width: 720,
  vcam_height: 1280,
  vcam_fps: 30,
  acc_hat: "none",
  acc_headset: "none",
  acc_glasses: "none",
  acc_mask: "none",
  acc_wings: "none",
  acc_extra: "none",
  acc_custom_path: "",
  acc_custom_x: 0,
  acc_custom_y: 0,
  acc_custom_scale: 100,
  acc_custom_layer: "front",
};

const DEFAULT_VCAM: VcamStatus = {
  state: "not_installed",
  installed: false,
  device_name: "Glen Dongo Virtual Camera",
  width: 720,
  height: 1280,
  fps: 30,
  frames_sent: 0,
  message: "Kamera virtual belum terpasang.",
  dll_path: "",
};

function esc(str: string): string {
  return str
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function vcamBadge(s: VcamStatus): { cls: string; label: string } {
  switch (s.state) {
    case "active":
      return { cls: "on", label: "Aktif" };
    case "starting":
      return { cls: "warn", label: "Menyiapkan…" };
    case "error":
      return { cls: "err", label: "Error" };
    case "stopped":
      return { cls: "", label: "Mati" };
    default:
      return { cls: "warn", label: "Belum terpasang" };
  }
}

const ACCENT_PRESETS: Array<{ key: string; hex: string; label: string }> = [
  { key: "tangerine", hex: "#F07C42", label: "Tangerine" },
  { key: "matcha", hex: "#247356", label: "Matcha" },
  { key: "sky", hex: "#2B72C9", label: "Sky" },
  { key: "plum", hex: "#7A56B8", label: "Plum" },
];

function applyTheme(theme: "light" | "dark", accentColor = "#F07C42"): void {
  document.documentElement.dataset.theme = theme === "dark" ? "dark" : "light";
  const upper = (accentColor || "#F07C42").toUpperCase();
  const preset = ACCENT_PRESETS.find((p) => p.hex === upper) ?? ACCENT_PRESETS[0];
  document.documentElement.dataset.accent = preset.key;
}

async function initMain(): Promise<void> {
  let cfg = await invoke<AppSettings>("get_settings").catch(() => DEFAULT_SETTINGS);
  applyTheme(cfg.theme, cfg.accent_color);
  let status = await invoke<RuntimeStatus>("get_runtime_status").catch(() => ({
    hook_active: false,
    settings_path: "",
  }));
  let vcam = await invoke<VcamStatus>("get_vcam_status").catch(() => DEFAULT_VCAM);

  let activeTab: NavTab = "main";
  let activeAccCat: AccSlot = "hat";
  let liveStage: BongoStage | null = null;
  let accCustomDataUrl = "";
  let accCustomLoadedPath = "";
  let pulseKeyTimer: number | null = null;
  let pulseMouseTimer: number | null = null;
  const win = getCurrentWindow();

  const ensureCustomDataUrl = async (path: string) => {
    if (!path) {
      accCustomDataUrl = "";
      accCustomLoadedPath = "";
      return;
    }
    if (accCustomLoadedPath === path) return;
    accCustomLoadedPath = path;
    accCustomDataUrl = await invoke<string>("read_accessory_data_url", { path }).catch(() => "");
  };
  await ensureCustomDataUrl(cfg.acc_custom_path);

  const syncStageCfg = () => {
    liveStage?.configure({
      tapStyle: cfg.tap_style,
      keycapLabelDir: cfg.keycap_label_dir,
      keyboardSide: cfg.keyboard_side,
      accHat: cfg.acc_hat,
      accHeadset: cfg.acc_headset,
      accGlasses: cfg.acc_glasses,
      accMask: cfg.acc_mask,
      accWings: cfg.acc_wings,
      accExtra: cfg.acc_extra,
      accCustomDataUrl,
      accCustomX: cfg.acc_custom_x,
      accCustomY: cfg.acc_custom_y,
      accCustomScale: cfg.acc_custom_scale,
      accCustomLayer: cfg.acc_custom_layer,
      mirrored: cfg.mirror_character,
      speed: cfg.animation_speed,
      opacity: cfg.character_opacity,
    });
  };

  const saveCfg = async (patch: Partial<AppSettings>, rerender = true) => {
    const next = { ...cfg, ...patch };
    cfg = await invoke<AppSettings>("save_settings", { newSettings: next }).catch(() => next);
    applyTheme(cfg.theme, cfg.accent_color);
    await ensureCustomDataUrl(cfg.acc_custom_path);
    status = await invoke<RuntimeStatus>("get_runtime_status").catch(() => status);
    syncStageCfg();
    if (rerender) render();
  };

  const toggleVcam = async () => {
    if (vcam.state === "active" || vcam.state === "starting") {
      vcam = await invoke<VcamStatus>("stop_vcam").catch((e) => ({
        ...vcam,
        state: "error",
        message: String(e),
      }));
    } else {
      vcam = await invoke<VcamStatus>("start_vcam").catch((e) => ({
        ...vcam,
        state: "error",
        message: String(e),
      }));
    }
    render();
  };

  const bgPreviewStyle = (): string => {
    if (cfg.vcam_bg_mode === "solid") {
      return `background:${esc(cfg.vcam_bg_color)}`;
    }
    if (cfg.vcam_bg_mode === "image" && cfg.vcam_bg_image) {
      return `background:#181a18`;
    }
    return `background:#00B140`;
  };

  const navDefs: Array<{ id: NavTab; label: string; icon: string }> = [
    { id: "main", label: "Main", icon: "home" },
    { id: "stream", label: "Stream Output", icon: "video" },
    { id: "settings", label: "Settings", icon: "settings" },
    { id: "appearance", label: "Appearance", icon: "palette" },
    { id: "accessories", label: "Aksesoris Karakter", icon: "sparkles" },
    { id: "about", label: "About", icon: "info" },
  ];

  const pageMeta: Record<NavTab, { title: string; sub: string }> = {
    main: { title: "Main", sub: "Meja Glen Dongo & kontrol Virtual Camera" },
    stream: { title: "Stream Output", sub: "Konfigurasi & pemasangan Glen Dongo Virtual Camera" },
    settings: { title: "Settings", sub: "Semua pengaturan tersimpan otomatis di lokal" },
    appearance: { title: "Appearance", sub: "Gaya ketuk, arah huruf, & posisi keyboard" },
    accessories: { title: "Aksesoris Karakter", sub: "37 aksesoris siap pakai (topi, headset, kacamata, masker, sayap, efek) & PNG kustom" },
    about: { title: "About", sub: "Tentang aplikasi, fitur utama, privasi, & info sistem" },
  };

  const renderVcamPrimaryBtn = (id: string): string => {
    const busy = vcam.state === "starting";
    const running = vcam.state === "active";
    if (!vcam.installed) {
      return `<button class="btn btn-primary" id="${id}-install">${ICONS.download}<span>Pasang Kamera Virtual</span></button>`;
    }
    return `
      <button class="btn ${running ? "btn-danger" : "btn-primary"}" id="${id}" ${busy ? "disabled" : ""}>
        ${running ? ICONS.stop : ICONS.play}
        <span>${running ? "Stop Virtual Cam" : busy ? "Menyiapkan…" : "Start Virtual Cam"}</span>
      </button>
    `;
  };

  const renderContent = (): string => {
    const vb = vcamBadge(vcam);

    if (activeTab === "main") {
      return `
        <div class="stage">
          <span class="pill on stage-badge"><span class="dot"></span>${status.hook_active ? "Deteksi Aktif" : "Siap"}</span>
          <div id="main-stage" class="stage-host"></div>
        </div>
        ${vcam.state === "error" ? `<div class="error-banner">${ICONS.alert}<span>${esc(vcam.message)}</span></div>` : ""}
        <div class="main-bottom">
          <div class="status-col">
            <div class="pill-row">
              <span class="pill ${cfg.react_keyboard ? "on" : ""}" id="pill-key"><span class="dot"></span>${ICONS.keyboard}<span>Keyboard: ${cfg.react_keyboard ? "Aktif" : "Mati"}</span></span>
              <span class="pill ${cfg.react_mouse ? "on" : ""}" id="pill-mouse"><span class="dot"></span>${ICONS.mouse}<span>Mouse: ${cfg.react_mouse ? "Aktif" : "Mati"}</span></span>
              <span class="pill ${vb.cls}" id="pill-vcam"><span class="dot"></span>${ICONS.video}<span>Virtual Cam: ${vb.label}</span></span>
            </div>
          </div>
          <div class="action-col">
            <div class="btn-row">
              <button class="btn btn-secondary" data-go-stream>${ICONS.settings}<span>Atur Output</span></button>
              ${renderVcamPrimaryBtn("btn-vcam-main")}
            </div>
          </div>
        </div>
      `;
    }

    if (activeTab === "stream") {
      const resKey = `${cfg.vcam_width}x${cfg.vcam_height}`;
      const isPortrait = cfg.vcam_height > cfg.vcam_width;
      return `
        <div class="stream-grid">
          <div class="card preview-panel">
            <div class="preview-head">
              <span class="card-title" style="margin:0">Preview Output</span>
              <span class="pill ${vb.cls}"><span class="dot"></span>${vb.label}</span>
            </div>
            <div class="chroma-box ${isPortrait ? "" : "landscape"}" style="${bgPreviewStyle()}">
              <span class="ratio-tag">${isPortrait ? "9:16" : "16:9"} · ${cfg.vcam_width}×${cfg.vcam_height} · ${cfg.vcam_fps} FPS</span>
              <div id="stream-stage" style="width:100%"></div>
            </div>
            <div class="device-row">${ICONS.video}<span>${esc(vcam.device_name)}</span></div>
            ${renderVcamPrimaryBtn("btn-vcam-stream")}
            <div class="btn-row" style="width:100%">
              ${
                vcam.installed
                  ? `<button class="btn btn-danger btn-sm" id="btn-vcam-uninstall" style="flex:1">${ICONS.trash}<span>Hapus kamera virtual</span></button>`
                  : `<button class="btn btn-secondary btn-sm" id="btn-vcam-recheck" style="flex:1"><span>Cek ulang status</span></button>`
              }
            </div>
          </div>
          <div class="stream-right">
            ${vcam.state === "error" || !vcam.installed ? `<div class="${vcam.state === "error" ? "error-banner" : "note-banner"}">${ICONS.alert}<span>${esc(vcam.message)}</span></div>` : ""}
            <div class="card">
              <div class="card-title">Format & Frame Rate</div>
              <div class="seg-row" style="margin-bottom:6px">
                <button class="seg-btn ${resKey === "720x1280" ? "active" : ""}" data-vcam-res="720x1280">9:16 · 720×1280</button>
                <button class="seg-btn ${resKey === "1080x1920" ? "active" : ""}" data-vcam-res="1080x1920">HD 1080×1920</button>
                <button class="seg-btn ${resKey === "1280x720" ? "active" : ""}" data-vcam-res="1280x720">16:9 · 1280×720</button>
                <button class="seg-btn ${resKey === "1920x1080" ? "active" : ""}" data-vcam-res="1920x1080">16:9 · HD 1920×1080</button>
              </div>
              <div class="seg-row">
                <button class="seg-btn ${cfg.vcam_fps === 30 ? "active" : ""}" data-vcam-fps="30">30 FPS (Default)</button>
                <button class="seg-btn ${cfg.vcam_fps === 60 ? "active" : ""}" data-vcam-fps="60">60 FPS</button>
              </div>
              ${resKey === "1080x1920" || resKey === "1920x1080" ? `<p class="muted-note" style="margin-top:6px">Mode <strong>HD ${cfg.vcam_width}×${cfg.vcam_height}</strong> lebih berat (~71–76 MB RAM idle) dibanding 720p (~54 MB). DLL mendukung negosiasi <strong>${cfg.vcam_width}×${cfg.vcam_height} @ 30 &amp; 60 FPS</strong>.</p>` : ""}
            </div>
            <div class="card">
              <div class="card-title">Latar Virtual Camera</div>
              <div class="seg-row" style="margin-bottom:6px">
                <button class="seg-btn ${cfg.vcam_bg_mode === "chroma" ? "active" : ""}" data-bg-mode="chroma">Hijau Chroma</button>
                <button class="seg-btn ${cfg.vcam_bg_mode === "solid" ? "active" : ""}" data-bg-mode="solid">Warna Polos</button>
                <button class="seg-btn ${cfg.vcam_bg_mode === "image" ? "active" : ""}" data-bg-mode="image">Gambar Sendiri</button>
              </div>
              ${
                cfg.vcam_bg_mode === "solid"
                  ? `<div style="display:flex;align-items:center;gap:8px;margin-top:4px"><input type="color" id="vcam-color" value="${esc(cfg.vcam_bg_color)}" /><span style="font-size:11px;color:var(--text-secondary)">${esc(cfg.vcam_bg_color)}</span></div>`
                  : cfg.vcam_bg_mode === "image"
                  ? `<div style="display:flex;gap:6px;margin-top:4px"><input class="kbd-input" style="flex:1;text-align:left" id="vcam-img-path" placeholder="Path gambar PNG/JPG lokal…" value="${esc(cfg.vcam_bg_image)}" /><button class="btn btn-secondary btn-sm" id="btn-save-img">Pakai</button></div>`
                  : ""
              }
              <p class="muted-note">Virtual camera tidak membawa transparansi. Gunakan hijau chroma untuk dihapus di aplikasi live streaming.</p>
            </div>
            <div class="info-box">
              <h3>${ICONS.help}<span>Sambung ke TikTok LIVE Studio</span></h3>
              <p><strong>1.</strong> Pastikan status <strong>Glen Dongo Virtual Camera</strong> sudah terpasang dan klik <strong>Start Virtual Cam</strong>.</p>
              <p><strong>2.</strong> Di TikTok LIVE Studio, pilih <em>Add Source → Camera / Video Capture Device</em> → pilih <strong>"Glen Dongo Virtual Camera"</strong>.</p>
              <p><strong>3.</strong> Bila ingin latar transparan, aktifkan penghapus latar hijau (<em>Chroma Key</em>) di pengaturan sumber kamera bila tersedia di versi TikTok LIVE Studio Anda.</p>
              <p style="margin-top:4px;font-size:10px;color:var(--secondary);font-weight:700">Tip: jika mengubah resolusi/FPS saat TikTok LIVE Studio terbuka, restart TikTok LIVE Studio agar daftar preset ikut diperbarui.</p>
            </div>
          </div>
        </div>
      `;
    }

    if (activeTab === "settings") {
      return `
        <div class="settings-grid">
          <div class="settings-col">
            <div class="sec-label">Keyboard & Animasi</div>
            <div class="setting-row compact">
              <div class="setting-meta"><strong>Gaya Ketuk</strong><span>Palu atau tangan saja</span></div>
              <div class="seg-row" style="gap:4px;flex-wrap:nowrap;flex-shrink:0">
                <button class="seg-btn ${cfg.tap_style === "hammer" ? "active" : ""}" data-tap-style="hammer" style="padding:3px 10px;font-size:11px">Palu</button>
                <button class="seg-btn ${cfg.tap_style === "hand" ? "active" : ""}" data-tap-style="hand" style="padding:3px 10px;font-size:11px">Tangan</button>
              </div>
            </div>
            <div class="setting-row compact">
              <div class="setting-meta"><strong>Arah Huruf</strong><span>Tegak atau terbalik (Bongo Cat)</span></div>
              <div class="seg-row" style="gap:4px">
                <button class="seg-btn ${cfg.keycap_label_dir === "upright" ? "active" : ""}" data-label-dir="upright" style="padding:3px 9px;font-size:11px">Tegak</button>
                <button class="seg-btn ${cfg.keycap_label_dir === "inverted" ? "active" : ""}" data-label-dir="inverted" style="padding:3px 9px;font-size:11px">Terbalik</button>
              </div>
            </div>
            <div class="setting-row compact">
              <div class="setting-meta"><strong>Posisi Keyboard</strong><span>Sisi keyboard & arah miring alas</span></div>
              <div class="seg-row" style="gap:4px">
                <button class="seg-btn ${cfg.keyboard_side === "left" ? "active" : ""}" data-kb-side="left" style="padding:3px 10px;font-size:11px">Kiri</button>
                <button class="seg-btn ${cfg.keyboard_side === "right" ? "active" : ""}" data-kb-side="right" style="padding:3px 10px;font-size:11px">Kanan</button>
              </div>
            </div>
            <div class="setting-row compact">
              <div class="setting-meta"><strong>Animation Speed</strong><span>${cfg.animation_speed.toFixed(1)}× · animasi halus</span></div>
              <input type="range" id="set-speed" min="0.4" max="2.2" step="0.1" value="${cfg.animation_speed}" />
            </div>
            <div class="setting-row compact">
              <div class="setting-meta"><strong>Opacity Karakter</strong><span>${cfg.character_opacity}%</span></div>
              <input type="range" id="set-opacity" min="25" max="100" step="5" value="${cfg.character_opacity}" />
            </div>
          </div>
          <div class="settings-col">
            <div class="sec-label">Reaksi Input</div>
            <div class="setting-row compact">
              <div class="setting-meta"><strong>Reaksi Keyboard</strong><span>W, A, S, D, Z, X, C, 1–4, Shift, Alt, Space, Ctrl + umum</span></div>
              <button class="toggle ${cfg.react_keyboard ? "on" : ""}" data-toggle="react_keyboard"></button>
            </div>
            <div class="setting-row compact">
              <div class="setting-meta"><strong>Reaksi Mouse</strong><span>Ikut gerak & klik kiri/kanan</span></div>
              <button class="toggle ${cfg.react_mouse ? "on" : ""}" data-toggle="react_mouse"></button>
            </div>
            <div class="sec-label">Virtual Camera & Aplikasi</div>
            <div class="setting-row compact">
              <div class="setting-meta"><strong>Status Perangkat</strong><span>${esc(vcam.device_name)}</span></div>
              <span class="pill ${vb.cls}"><span class="dot"></span>${vb.label}</span>
            </div>
            <div class="setting-row compact">
              <div class="setting-meta"><strong>Format Output</strong><span>${cfg.vcam_width}×${cfg.vcam_height} · ${cfg.vcam_fps} FPS</span></div>
              <button class="btn btn-secondary btn-sm" data-go-stream>Buka Stream Output</button>
            </div>
            <div class="setting-row compact">
              <div class="setting-meta"><strong>Tutup ke Tray</strong><span>Default mati: tombol X keluar penuh</span></div>
              <button class="toggle ${cfg.close_to_tray ? "on" : ""}" data-toggle="close_to_tray"></button>
            </div>
          </div>
        </div>
        <div class="settings-footer">
          <span style="font-size:11px;color:var(--text-secondary);font-weight:600">Tersimpan di komputer lokal (${esc(status.settings_path || "%APPDATA%\\GlenDongo\\settings.json")}).</span>
          <button class="btn btn-danger btn-sm" id="btn-reset">${ICONS.reset}<span>Reset ke default</span></button>
        </div>
      `;
    }

    if (activeTab === "appearance") {
      return `
        <div class="appearance-grid">
          <div class="appearance-left">
            <div class="card">
              <div class="card-title">Gaya Ketuk</div>
              <div class="seg-row" style="margin-top:4px;gap:6px">
                <button class="seg-btn ${cfg.tap_style === "hammer" ? "active" : ""}" data-tap-style="hammer">Palu</button>
                <button class="seg-btn ${cfg.tap_style === "hand" ? "active" : ""}" data-tap-style="hand">Tangan</button>
              </div>
            </div>
            <div class="card">
              <div class="card-title">Arah Huruf</div>
              <div class="seg-row" style="margin-top:4px;gap:6px">
                <button class="seg-btn ${cfg.keycap_label_dir === "upright" ? "active" : ""}" data-label-dir="upright">Tegak</button>
                <button class="seg-btn ${cfg.keycap_label_dir === "inverted" ? "active" : ""}" data-label-dir="inverted">Terbalik (Bongo Cat)</button>
              </div>
            </div>
            <div class="card">
              <div class="card-title">Posisi Keyboard</div>
              <div class="seg-row" style="margin-top:4px;gap:6px">
                <button class="seg-btn ${cfg.keyboard_side === "left" ? "active" : ""}" data-kb-side="left">Kiri</button>
                <button class="seg-btn ${cfg.keyboard_side === "right" ? "active" : ""}" data-kb-side="right">Kanan</button>
              </div>
            </div>
            <div class="card">
              <div class="card-title">Tema Aplikasi</div>
              <div class="seg-row" style="margin-top:4px;gap:6px">
                <button class="seg-btn ${cfg.theme === "light" ? "active" : ""}" data-theme-choice="light">${ICONS.sun.replace('<svg', '<svg style="width:13px;height:13px;display:inline;vertical-align:-2px;margin-right:4px"')}Terang</button>
                <button class="seg-btn ${cfg.theme === "dark" ? "active" : ""}" data-theme-choice="dark">${ICONS.moon.replace('<svg', '<svg style="width:13px;height:13px;display:inline;vertical-align:-2px;margin-right:4px"')}Gelap</button>
              </div>
            </div>
            <div class="card">
              <div class="card-title">Warna Aksen & Mirror</div>
              <div class="accent-mirror-row">
                <div class="swatch-row" style="margin:0" role="group" aria-label="Pilih warna aksen">
                  ${ACCENT_PRESETS.map((p) => {
                    const selected = (cfg.accent_color || "#F07C42").toUpperCase() === p.hex;
                    return `<button type="button" class="swatch ${selected ? "selected" : ""}" style="background:${p.hex}" data-accent-color="${p.hex}" title="${p.label}" aria-label="Aksen ${p.label}" aria-pressed="${selected}"></button>`;
                  }).join("")}
                </div>
                <div class="mirror-inline">
                  <span class="mirror-inline-label">Mirror</span>
                  <button class="toggle ${cfg.mirror_character ? "on" : ""}" data-toggle="mirror_character" title="Mirror Karakter"></button>
                </div>
              </div>
            </div>
          </div>
          <div class="card preview-card">
            <div class="preview-head">
              <span class="card-title" style="margin:0">Preview Langsung</span>
              <span class="pill on"><span class="dot"></span>${cfg.theme === "dark" ? "Mode Gelap" : "Mode Terang"}</span>
            </div>
            <div class="preview-stage">
              <div id="app-stage" style="width:100%"></div>
            </div>
            <div class="dir-status">
              <div>
                <strong>Status Arah</strong>
                <span>${cfg.mirror_character ? "Terbalik (hadap kiri)" : "Normal (hadap kanan)"}</span>
              </div>
              <span class="pill ${cfg.mirror_character ? "on" : ""}">${cfg.mirror_character ? "Cermin: Aktif" : "Arah Asli"}</span>
            </div>
          </div>
        </div>
      `;
    }

    if (activeTab === "accessories") {
      const catIcons: Record<AccSlot, string> = {
        hat: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M4 15a8 8 0 0 1 16 0v1H4z"/><path d="M2 16h20l-1 3H3z"/><circle cx="12" cy="5.5" r="1.5"/></svg>',
        headset: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M4 14v-2a8 8 0 0 1 16 0v2"/><rect x="3" y="13" width="4" height="7" rx="2"/><rect x="17" y="13" width="4" height="7" rx="2"/></svg>',
        glasses: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"><circle cx="7.5" cy="13" r="3.5"/><circle cx="16.5" cy="13" r="3.5"/><path d="M11 13h2M4 12l1.5-5M20 12l-1.5-5"/></svg>',
        mask: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M4 9q8-3 16 0v4q-8 6-16 0z"/><path d="M4 10H2M20 10h2M7.5 12h9"/></svg>',
        wings: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M11 16C7 15 4 11 3 6c3 1 5 3 6 5 1 2 2 3 2 5zM13 16c4-1 7-5 8-10-3 1-5 3-6 5-1 2-2 3-2 5z"/></svg>',
        extra: ICONS.sparkles,
      };
      const catDefs: Array<{ slot: AccSlot; label: string; heading: string; hint: string; cur: string; cols3?: boolean }> = [
        { slot: "hat", label: "Topi", heading: "Topi & Hiasan Kepala", hint: "auto-sembunyi saat Space", cur: cfg.acc_hat },
        { slot: "headset", label: "Headset", heading: "Headset & Perlengkapan", hint: "7 model", cur: cfg.acc_headset },
        { slot: "glasses", label: "Kacamata", heading: "Kacamata & Wajah", hint: "5 model", cur: cfg.acc_glasses },
        { slot: "mask", label: "Masker", heading: "Masker & Penutup Wajah", hint: "6 model", cur: cfg.acc_mask },
        { slot: "wings", label: "Sayap", heading: "Sayap (Belakang Karakter)", hint: "di belakang badan", cur: cfg.acc_wings, cols3: true },
        { slot: "extra", label: "Lainnya", heading: "Efek & Aksesoris Lainnya", hint: "bisa digabung semua", cur: cfg.acc_extra, cols3: true },
      ];
      const activeDef = catDefs.find((c) => c.slot === activeAccCat) ?? catDefs[0];
      const slotItems = getAccItemsBySlot(activeDef.slot);
      const fileName = cfg.acc_custom_path
        ? cfg.acc_custom_path.split(/[\\/]/).pop() ?? cfg.acc_custom_path
        : "Belum ada file PNG";
      const equippedLabels: string[] = [];
      if (cfg.acc_hat !== "none") equippedLabels.push(getAccLabel("hat", cfg.acc_hat));
      if (cfg.acc_headset !== "none") equippedLabels.push(getAccLabel("headset", cfg.acc_headset));
      if (cfg.acc_glasses !== "none") equippedLabels.push(getAccLabel("glasses", cfg.acc_glasses));
      if (cfg.acc_mask !== "none") equippedLabels.push(getAccLabel("mask", cfg.acc_mask));
      if (cfg.acc_wings !== "none") equippedLabels.push(getAccLabel("wings", cfg.acc_wings));
      if (cfg.acc_extra !== "none") equippedLabels.push(getAccLabel("extra", cfg.acc_extra));
      if (cfg.acc_custom_path) equippedLabels.push("PNG");
      const summaryText = equippedLabels.length > 0 ? equippedLabels.join(" · ") : "Belum ada aksesoris dipakai";

      const checkBadge = `<span class="acc-tile-check">${ICONS.check}</span>`;
      const gridHtml = `
        <button type="button" class="acc-tile ${activeDef.cur === "none" ? "active" : ""}" data-acc-pick="${activeDef.slot}:none">
          ${activeDef.cur === "none" ? checkBadge : ""}
          ${NONE_THUMB_SVG}
          <span>Tanpa</span>
        </button>
        ${slotItems
          .map((it) => {
            const on = activeDef.cur === it.id;
            return `<button type="button" class="acc-tile ${on ? "active" : ""}" data-acc-pick="${it.slot}:${it.id}" title="${esc(it.label)}">
              ${on ? checkBadge : ""}
              <img src="/accessories/${it.file}" alt="${esc(it.label)}" draggable="false" />
              <span>${esc(it.label)}</span>
            </button>`;
          })
          .join("")}
      `;

      return `
        <div class="acc-grid">
          <div class="acc-left">
            <div class="card">
              <div class="card-title"><span>Kategori Aksesoris</span><span style="font-size:10px;font-weight:700;color:var(--secondary)">${equippedLabels.length} aktif</span></div>
              <div class="acc-cat-bar">
                ${catDefs
                  .map((c) => {
                    const has = c.cur !== "none" || (c.slot === "extra" && Boolean(cfg.acc_custom_path));
                    return `<button type="button" class="acc-cat-btn ${activeAccCat === c.slot ? "active" : ""}" data-acc-cat="${c.slot}">
                      ${has ? `<span class="acc-cat-dot"></span>` : ""}
                      ${catIcons[c.slot]}
                      <span>${c.label}</span>
                    </button>`;
                  })
                  .join("")}
              </div>
            </div>
            <div class="card" style="${activeAccCat === "extra" ? "" : "flex:1;min-height:0"}">
              <div class="card-title"><span>${activeDef.heading}</span><span style="font-size:9.5px;font-weight:600;color:var(--text-secondary)">${activeDef.hint}</span></div>
              <div class="acc-item-grid ${activeDef.cols3 ? "cols-3" : ""}">
                ${gridHtml}
              </div>
            </div>
            ${
              activeAccCat === "extra"
                ? `<div class="card">
                    <div class="card-title"><span>Aksesoris PNG Sendiri (Offline)</span></div>
                    <div class="btn-row" style="align-items:center;gap:6px">
                      <button class="btn btn-secondary btn-sm" id="btn-acc-pick">Pilih PNG</button>
                      ${cfg.acc_custom_path ? `<button class="btn btn-danger btn-sm" id="btn-acc-clear">${ICONS.trash}<span>Hapus</span></button>` : ""}
                      <span style="font-size:10px;color:var(--text-secondary);overflow:hidden;text-overflow:ellipsis;white-space:nowrap;flex:1" title="${esc(cfg.acc_custom_path)}">${esc(fileName)}</span>
                    </div>
                    <div class="acc-slider-row"><span>Posisi X (${cfg.acc_custom_x})</span><input type="range" id="acc-x" min="-200" max="200" step="2" value="${cfg.acc_custom_x}" ${cfg.acc_custom_path ? "" : "disabled"} /></div>
                    <div class="acc-slider-row"><span>Posisi Y (${cfg.acc_custom_y})</span><input type="range" id="acc-y" min="-200" max="200" step="2" value="${cfg.acc_custom_y}" ${cfg.acc_custom_path ? "" : "disabled"} /></div>
                    <div class="acc-slider-row"><span>Ukuran (${cfg.acc_custom_scale}%)</span><input type="range" id="acc-scale" min="20" max="200" step="5" value="${cfg.acc_custom_scale}" ${cfg.acc_custom_path ? "" : "disabled"} /></div>
                    <div class="seg-row" style="margin-top:6px;gap:6px;align-items:center;justify-content:space-between">
                      <span style="font-size:10.2px;font-weight:700;color:var(--text-secondary)">Layer</span>
                      <div style="display:flex;gap:5px">
                        <button class="seg-btn ${cfg.acc_custom_layer === "front" ? "active" : ""}" data-acc-layer="front" ${cfg.acc_custom_path ? "" : "disabled"}>Depan</button>
                        <button class="seg-btn ${cfg.acc_custom_layer === "back" ? "active" : ""}" data-acc-layer="back" ${cfg.acc_custom_path ? "" : "disabled"}>Belakang</button>
                      </div>
                    </div>
                  </div>`
                : ""
            }
          </div>
          <div class="card preview-card">
            <div class="preview-head">
              <span class="card-title" style="margin:0">Preview Langsung</span>
              <span class="pill on"><span class="dot"></span>Sinkron ke Virtual Cam</span>
            </div>
            <div class="preview-stage">
              <div id="acc-stage" style="width:100%"></div>
            </div>
            <div class="dir-status" style="gap:8px">
              <div style="min-width:0">
                <strong>Aksesoris Aktif (${equippedLabels.length})</strong>
                <span style="display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis" title="${esc(summaryText)}">${esc(summaryText)}</span>
              </div>
              <button class="btn btn-secondary btn-sm" style="flex-shrink:0" id="btn-acc-reset">Lepas Semua</button>
            </div>
          </div>
        </div>
      `;
    }

    const badge = vcamBadge(vcam);
    const shortSettings = status.settings_path
      ? status.settings_path.split(/[\\/]/).slice(-2).join("\\")
      : "GlenDongo\\settings.json";
    const allowedKeys = [
      "1", "2", "3", "4",
      "W", "A", "S", "D",
      "Z", "X", "C",
      "SHIFT", "CTRL", "ALT", "SPACE",
    ];
    return `
      <div class="about-wrap">
        <div class="about-hero">
          <div class="about-avatar"><img src="/layers/cool-normal.png" alt="Glen Dongo" /></div>
          <div class="about-hero-body">
            <div class="about-title-row">
              <span class="about-title">Glen Dongo</span>
              <span class="about-badge accent">v0.2.0</span>
              <span class="about-badge safe">100% Offline</span>
              <span class="about-badge">Virtual Camera</span>
            </div>
            <p class="about-tagline">Desktop companion interaktif ala Bongo Cat untuk live streaming — ringan, tajam, dan siap langsung dipakai di TikTok LIVE Studio.</p>
          </div>
          <div class="about-hero-actions">
            <button type="button" class="btn btn-primary" id="btn-about-copy">${ICONS.copy}<span>Salin Info</span></button>
            <button type="button" class="btn btn-secondary" id="btn-about-folder">${ICONS.folder}<span>Folder Config</span></button>
          </div>
        </div>

        <div class="about-grid">
          <div class="about-col">
            <div class="card about-card" style="flex:1">
              <div class="card-title">${ICONS.sparkles}<span>Ringkasan Fitur</span></div>
              <div class="about-feat-grid">
                <div class="about-feat">
                  <div class="about-feat-head"><span class="about-feat-ico">${ICONS.video}</span>DirectShow VCam</div>
                  <p>Output 9:16 (720×1280, 1080×1920) &amp; 16:9 (1280×720, 1920×1080) hingga 60 FPS.</p>
                </div>
                <div class="about-feat">
                  <div class="about-feat-head"><span class="about-feat-ico">${ICONS.keyboard}</span>Reaksi Real-Time</div>
                  <p>Gaya ketuk palu/tangan, ekspresi Cool (WASD + Space), &amp; pelacak klik/gerak mouse.</p>
                </div>
                <div class="about-feat">
                  <div class="about-feat-head"><span class="about-feat-ico">${ICONS.palette}</span>Aksesoris &amp; Tema</div>
                  <p>Topi, headset, upload PNG kustom, mode gelap/terang, &amp; 4 warna aksen tersinkron.</p>
                </div>
                <div class="about-feat">
                  <div class="about-feat-head"><span class="about-feat-ico">${ICONS.shield}</span>Ringan &amp; Privat</div>
                  <p>Render native Rust tanpa kirim frame lewat IPC, berhenti saat diam, nol koneksi internet.</p>
                </div>
              </div>
            </div>

            <div class="card about-card">
              <div class="card-title">${ICONS.keyboard}<span>Tombol yang Dikenali</span></div>
              <div class="about-keys">
                ${allowedKeys.map((k) => `<span class="about-keycap">${k}</span>`).join("")}
              </div>
              <p class="about-note">Tombol di luar daftar ini hanya memicu ketukan umum tanpa menyimpan identitas tombol, tanpa log, dan tanpa telemetri.</p>
            </div>
          </div>

          <div class="about-col">
            <div class="card about-card" style="flex:1">
              <div class="card-title">${ICONS.info}<span>Info &amp; Status Sistem</span></div>
              <div class="about-kv-list">
                <div class="about-kv"><span>Versi Aplikasi</span><strong>0.2.0</strong></div>
                <div class="about-kv"><span>Kamera Virtual</span><span class="pill ${badge.cls}"><span class="dot"></span>${badge.label}</span></div>
                <div class="about-kv"><span>Nama Device</span><strong title="${esc(vcam.device_name)}">Glen Dongo VCam</strong></div>
                <div class="about-kv"><span>Output Saat Ini</span><strong>${cfg.vcam_width}×${cfg.vcam_height} · ${cfg.vcam_fps} FPS</strong></div>
                <div class="about-kv"><span>Deteksi Input</span><span class="pill ${status.hook_active ? "on" : ""}"><span class="dot"></span>${status.hook_active ? "Aktif" : "Nonaktif"}</span></div>
                <div class="about-kv"><span>File Pengaturan</span><span class="about-kv-val" title="${esc(status.settings_path)}">${esc(shortSettings)}</span></div>
              </div>
            </div>

            <div class="card about-card">
              <div class="card-title">${ICONS.sparkles}<span>Teknologi &amp; Kredit</span></div>
              <div class="about-stack">
                <span class="about-chip">Tauri 2</span>
                <span class="about-chip">Rust</span>
                <span class="about-chip">TypeScript</span>
                <span class="about-chip">tiny-skia</span>
                <span class="about-chip">DirectShow DLL</span>
              </div>
              <p class="about-note">Tipografi: <strong>Fredoka</strong> &amp; <strong>Nunito</strong> (SIL OFL 1.1, dibundel offline). Terinspirasi dari mekanika interaktif ala Bongo Cat dengan aset &amp; kode khusus Glen Dongo.</p>
            </div>
          </div>
        </div>

        <div class="about-footer">
          <span>Dibuat untuk live streaming ringan, tajam, &amp; aman privasi.</span>
          <span>ID: <code>id.glendongo.companion</code> · Windows 64-bit</span>
        </div>
      </div>
    `;
  };

  const render = () => {
    liveStage?.dispose();
    liveStage = null;

    const meta = pageMeta[activeTab];
    root.innerHTML = `
      <div class="app-shell">
        <aside class="sidebar">
          <div class="brand" data-tauri-drag-region>
            <div class="brand-mark"><img src="/layers/cool-normal.png" alt="Logo" /></div>
            <div>
              <div class="brand-name">Glen Dongo</div>
              <div class="brand-sub">Virtual Camera · ${vcam.state === "active" ? "Aktif" : vcam.state === "starting" ? "Menyiapkan…" : "Offline"}</div>
            </div>
          </div>
          <nav class="nav-list">
            ${navDefs
              .map(
                (n) => `
              <button class="nav-item ${activeTab === n.id ? "active" : ""}" data-nav="${n.id}">
                ${ICONS[n.icon]}
                <span>${n.label}</span>
              </button>`
              )
              .join("")}
          </nav>
          <div class="privacy-card">
            <div class="privacy-head">${ICONS.shield}<span>Privasi aman</span></div>
            <p>Hanya mengenali W, A, S, D, Z, X, C, 1, 2, 3, 4, Shift, Alt, Space, Ctrl, dan klik/gerak mouse. Tombol lain jadi sinyal umum. Tanpa simpan, log, atau internet.</p>
          </div>
        </aside>
        <section class="pane">
          <header class="titlebar" data-tauri-drag-region>
            <div class="titlebar-text" data-tauri-drag-region>
              <h1>${meta.title}</h1>
              ${meta.sub ? `<p>${meta.sub}</p>` : ""}
            </div>
            <div class="titlebar-right">
              <div class="win-controls">
                <button class="win-btn" id="btn-min" title="Minimize ke taskbar">${ICONS.minus}</button>
                <button class="win-btn close" id="btn-close" title="${cfg.close_to_tray ? "Tutup ke tray" : "Keluar aplikasi"}">${ICONS.x}</button>
              </div>
            </div>
          </header>
          <main class="content">
            ${renderContent()}
          </main>
        </section>
      </div>
    `;

    document.getElementById("btn-min")!.addEventListener("click", () => win.minimize());
    document.getElementById("btn-close")!.addEventListener("click", () => {
      if (cfg.close_to_tray) {
        invoke("hide_main_to_tray");
      } else {
        win.close();
      }
    });
    document.querySelectorAll<HTMLButtonElement>("[data-nav]").forEach((btn) => {
      btn.addEventListener("click", () => {
        activeTab = btn.dataset.nav as NavTab;
        render();
      });
    });
    document.querySelectorAll<HTMLButtonElement>("[data-go-stream]").forEach((btn) => {
      btn.addEventListener("click", () => {
        activeTab = "stream";
        render();
      });
    });

    const stageHost =
      document.getElementById("main-stage") ??
      document.getElementById("stream-stage") ??
      document.getElementById("app-stage") ??
      document.getElementById("acc-stage");
    if (stageHost) {
      liveStage = new BongoStage(stageHost);
      syncStageCfg();
    }

    document.getElementById("btn-vcam-main")?.addEventListener("click", toggleVcam);
    document.getElementById("btn-vcam-stream")?.addEventListener("click", toggleVcam);
    ["btn-vcam-main-install", "btn-vcam-stream-install"].forEach((id) => {
      document.getElementById(id)?.addEventListener("click", async () => {
        vcam = await invoke<VcamStatus>("install_vcam").catch((e) => ({
          ...vcam,
          state: "error",
          message: String(e),
        }));
        render();
      });
    });
    document.getElementById("btn-vcam-uninstall")?.addEventListener("click", async () => {
      vcam = await invoke<VcamStatus>("uninstall_vcam").catch((e) => ({
        ...vcam,
        state: "error",
        message: String(e),
      }));
      render();
    });
    document.getElementById("btn-vcam-recheck")?.addEventListener("click", async () => {
      vcam = await invoke<VcamStatus>("get_vcam_status").catch(() => vcam);
      render();
    });

    document.querySelectorAll<HTMLButtonElement>("[data-tap-style]").forEach((b) => {
      b.addEventListener("click", () => {
        saveCfg({ tap_style: b.dataset.tapStyle as TapStyle });
      });
    });
    document.querySelectorAll<HTMLButtonElement>("[data-label-dir]").forEach((b) => {
      b.addEventListener("click", () => {
        saveCfg({ keycap_label_dir: b.dataset.labelDir as KeycapLabelDir });
      });
    });
    document.querySelectorAll<HTMLButtonElement>("[data-kb-side]").forEach((b) => {
      b.addEventListener("click", () => {
        saveCfg({ keyboard_side: b.dataset.kbSide as KeyboardSide });
      });
    });
    document.querySelectorAll<HTMLButtonElement>("[data-theme-choice]").forEach((b) => {
      b.addEventListener("click", () => {
        saveCfg({ theme: b.dataset.themeChoice as "light" | "dark" });
      });
    });
    document.querySelectorAll<HTMLButtonElement>("[data-accent-color]").forEach((b) => {
      b.addEventListener("click", () => {
        saveCfg({ accent_color: b.dataset.accentColor! });
      });
    });
    document.querySelectorAll<HTMLButtonElement>("[data-acc-cat]").forEach((b) => {
      b.addEventListener("click", () => {
        activeAccCat = b.dataset.accCat as AccSlot;
        render();
      });
    });
    document.querySelectorAll<HTMLButtonElement>("[data-acc-pick]").forEach((b) => {
      b.addEventListener("click", () => {
        const [slot, id] = b.dataset.accPick!.split(":");
        if (slot === "hat") saveCfg({ acc_hat: id as AccHat });
        else if (slot === "headset") saveCfg({ acc_headset: id as AccHeadset });
        else if (slot === "glasses") saveCfg({ acc_glasses: id as AccGlasses });
        else if (slot === "mask") saveCfg({ acc_mask: id as AccMask });
        else if (slot === "wings") saveCfg({ acc_wings: id as AccWings });
        else if (slot === "extra") saveCfg({ acc_extra: id as AccExtra });
      });
    });
    document.querySelectorAll<HTMLButtonElement>("[data-acc-layer]").forEach((b) => {
      b.addEventListener("click", () => {
        saveCfg({ acc_custom_layer: b.dataset.accLayer as AccCustomLayer });
      });
    });
    document.getElementById("btn-acc-pick")?.addEventListener("click", async () => {
      const picked = await invoke<string | null>("pick_accessory_png").catch(() => null);
      if (picked) {
        saveCfg({ acc_custom_path: picked });
      }
    });
    document.getElementById("btn-acc-clear")?.addEventListener("click", () => {
      saveCfg({ acc_custom_path: "" });
    });
    document.getElementById("btn-acc-reset")?.addEventListener("click", () => {
      saveCfg({
        acc_hat: "none",
        acc_headset: "none",
        acc_glasses: "none",
        acc_mask: "none",
        acc_wings: "none",
        acc_extra: "none",
        acc_custom_path: "",
        acc_custom_x: 0,
        acc_custom_y: 0,
        acc_custom_scale: 100,
        acc_custom_layer: "front",
      });
    });
    document.getElementById("btn-about-copy")?.addEventListener("click", async (e) => {
      const btn = e.currentTarget as HTMLButtonElement;
      const summary = [
        "Glen Dongo v0.2.0 (Windows 64-bit, offline)",
        `ID: id.glendongo.companion`,
        `Virtual Camera: ${vcam.device_name} (${vcam.state})`,
        `Output: ${cfg.vcam_width}x${cfg.vcam_height} @ ${cfg.vcam_fps} FPS`,
        `Deteksi Input: ${status.hook_active ? "Aktif" : "Nonaktif"}`,
        `Tema: ${cfg.theme} | Aksen: ${cfg.accent_color}`,
        `Gaya Ketuk: ${cfg.tap_style} | Arah Huruf: ${cfg.keycap_label_dir} | Posisi: ${cfg.keyboard_side}`,
      ].join("\n");
      try {
        await navigator.clipboard.writeText(summary);
        btn.innerHTML = `${ICONS.check}<span>Tersalin!</span>`;
      } catch {
        btn.innerHTML = `${ICONS.alert}<span>Gagal Salin</span>`;
      }
      window.setTimeout(() => {
        if (btn.isConnected) {
          btn.innerHTML = `${ICONS.copy}<span>Salin Info</span>`;
        }
      }, 1800);
    });
    document.getElementById("btn-about-folder")?.addEventListener("click", () => {
      invoke("open_settings_folder").catch(() => {});
    });
    document.getElementById("acc-x")?.addEventListener("change", (e) => {
      saveCfg({ acc_custom_x: Number((e.target as HTMLInputElement).value) });
    });
    document.getElementById("acc-y")?.addEventListener("change", (e) => {
      saveCfg({ acc_custom_y: Number((e.target as HTMLInputElement).value) });
    });
    document.getElementById("acc-scale")?.addEventListener("change", (e) => {
      saveCfg({ acc_custom_scale: Number((e.target as HTMLInputElement).value) });
    });
    document.querySelectorAll<HTMLButtonElement>("[data-vcam-res]").forEach((b) => {
      b.addEventListener("click", () => {
        const [w, h] = b.dataset.vcamRes!.split("x").map(Number);
        saveCfg({ vcam_width: w, vcam_height: h });
      });
    });
    document.querySelectorAll<HTMLButtonElement>("[data-vcam-fps]").forEach((b) => {
      b.addEventListener("click", () => {
        saveCfg({ vcam_fps: Number(b.dataset.vcamFps) });
      });
    });
    document.querySelectorAll<HTMLButtonElement>("[data-bg-mode]").forEach((b) => {
      b.addEventListener("click", () => {
        saveCfg({ vcam_bg_mode: b.dataset.bgMode as VcamBgMode });
      });
    });
    document.getElementById("vcam-color")?.addEventListener("change", (e) => {
      saveCfg({ vcam_bg_color: (e.target as HTMLInputElement).value });
    });
    document.getElementById("btn-save-img")?.addEventListener("click", () => {
      const inp = document.getElementById("vcam-img-path") as HTMLInputElement | null;
      if (inp) saveCfg({ vcam_bg_image: inp.value.trim() });
    });
    document.querySelectorAll<HTMLButtonElement>("[data-toggle]").forEach((b) => {
      b.addEventListener("click", () => {
        const key = b.dataset.toggle as keyof AppSettings;
        saveCfg({ [key]: !cfg[key] } as Partial<AppSettings>);
      });
    });
    document.getElementById("set-speed")?.addEventListener("change", (e) => {
      saveCfg({ animation_speed: Number((e.target as HTMLInputElement).value) });
    });
    document.getElementById("set-opacity")?.addEventListener("change", (e) => {
      saveCfg({ character_opacity: Number((e.target as HTMLInputElement).value) });
    });
    document.getElementById("btn-reset")?.addEventListener("click", async () => {
      cfg = await invoke<AppSettings>("reset_settings");
      applyTheme(cfg.theme, cfg.accent_color);
      await ensureCustomDataUrl(cfg.acc_custom_path);
      status = await invoke<RuntimeStatus>("get_runtime_status").catch(() => status);
      render();
    });
  };

  render();

  await listen<KeyStateEvent>("key-state", (ev) => {
    liveStage?.onKeyState(ev.payload);
    if (activeTab === "main" && ev.payload.down) {
      const el = document.getElementById("pill-key");
      el?.classList.add("pulse");
      if (pulseKeyTimer) clearTimeout(pulseKeyTimer);
      pulseKeyTimer = window.setTimeout(() => el?.classList.remove("pulse"), 140);
    }
  });
  await listen<MouseStateEvent>("mouse-state", (ev) => {
    liveStage?.onMouseState(ev.payload);
    if (activeTab === "main" && ev.payload.down) {
      const el = document.getElementById("pill-mouse");
      el?.classList.add("pulse");
      if (pulseMouseTimer) clearTimeout(pulseMouseTimer);
      pulseMouseTimer = window.setTimeout(() => el?.classList.remove("pulse"), 160);
    }
  });
  await listen<MouseMoveEvent>("mouse-move", (ev) => {
    liveStage?.onMouseMove(ev.payload);
  });
  await listen<AppSettings>("settings-updated", (ev) => {
    cfg = ev.payload;
    applyTheme(cfg.theme, cfg.accent_color);
    render();
  });
  await listen<VcamStatus>("vcam-status", (ev) => {
    vcam = ev.payload;
    render();
  });
  await listen("tray-toggle-vcam", () => {
    void toggleVcam();
  });

  // Prevent standalone Alt key from latching Windows/WebView2 system-menu mode
  window.addEventListener("keydown", (e) => {
    if (e.key === "Alt" && !e.ctrlKey && !e.shiftKey && !e.metaKey) {
      e.preventDefault();
    }
  });
  window.addEventListener("keyup", (e) => {
    if (e.key === "Alt" && !e.ctrlKey && !e.shiftKey && !e.metaKey) {
      e.preventDefault();
    }
  });
}

void initMain();
