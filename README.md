<div align="center">

<img src="src-tauri/icons/128x128.png" alt="Glen Dongo Logo" width="104" height="104" />

# Glen Dongo

**Desktop companion interaktif ala Bongo Cat untuk live streaming Windows — dengan DirectShow Virtual Camera native yang ringan, tajam, dan 100% offline.**

[![Release](https://img.shields.io/github/v/release/Chaerlyn05/glen-dongo?style=flat-square&color=F07C42&label=Release)](https://github.com/Chaerlyn05/glen-dongo/releases/latest)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-2B72C9?style=flat-square)](https://github.com/Chaerlyn05/glen-dongo/releases/latest)
[![Stack](https://img.shields.io/badge/Built%20with-Tauri%202%20%7C%20Rust%20%7C%20tiny--skia-247356?style=flat-square)](https://tauri.app/)
[![Offline](https://img.shields.io/badge/Privacy-100%25%20Offline-247356?style=flat-square)](#privasi--keamanan)
[![License](https://img.shields.io/badge/License-MIT-7A56B8?style=flat-square)](LICENSE)

[Unduh Installer](https://github.com/Chaerlyn05/glen-dongo/releases/latest) ·
[Tampilan](#tampilan-aplikasi) ·
[Fitur](#fitur-utama) ·
[Cara Pakai](#instalasi--sambung-ke-tiktok-live-studio) ·
[Privasi](#privasi--keamanan) ·
[Build Lokal](#pengembangan-lokal) ·
[FAQ](#troubleshooting--faq)

</div>

---

## Tentang Glen Dongo

**Glen Dongo** adalah aplikasi desktop companion ringan untuk live streaming di **TikTok LIVE Studio** (maupun aplikasi streaming lain yang membaca kamera DirectShow) **tanpa perlu membuka OBS**. Karakter bereaksi secara real-time terhadap ketikan keyboard dan klik/gerak mouse, sementara seluruh frame Virtual Camera dirender langsung di Rust (`tiny-skia`) sehingga tetap hemat RAM dan CPU saat bermain game.

<br />

## Tampilan Aplikasi

| Reaksi `W` (Kaget) · Virtual Cam Aktif | Reaksi `Space` (Ketiban Palu) · Keycap Menyala |
| :---: | :---: |
| <img src="docs/screenshots/main-kaget.png" alt="Glen Dongo Main Tab - Reaksi W" width="100%" /> | <img src="docs/screenshots/main-ketiban.png" alt="Glen Dongo Main Tab - Reaksi Space" width="100%" /> |

| Stream Output · Chroma Key & Preset Resolusi | Appearance · Mode Terang & Warna Aksen |
| :---: | :---: |
| <img src="docs/screenshots/stream-output.png" alt="Glen Dongo Stream Output" width="100%" /> | <img src="docs/screenshots/appearance-light.png" alt="Glen Dongo Appearance Light Sky" width="100%" /> |

| Aksesoris Karakter · 6 Kategori (37 Item) | Combo Aksesoris Live (`Main`) |
| :---: | :---: |
| <img src="docs/screenshots/accessories.png" alt="Glen Dongo Aksesoris Karakter v2" width="100%" /> | <img src="docs/screenshots/main-combo.png" alt="Glen Dongo Main Tab - Combo Aksesoris" width="100%" /> |

<p align="center">
  <strong>Halaman About &amp; Info Sistem Live</strong><br />
  <img src="docs/screenshots/about.png" alt="Glen Dongo About" width="68%" />
</p>

---: | :---: |
| <img src="docs/screenshots/main-kaget.png" alt="Glen Dongo Main Tab - Reaksi W" width="100%" /> | <img src="docs/screenshots/main-ketiban.png" alt="Glen Dongo Main Tab - Reaksi Space" width="100%" /> |

| Stream Output · Chroma Key & Preset Resolusi | Appearance · Mode Terang & Warna Aksen |
| :---: | :---: |
| <img src="docs/screenshots/stream-output.png" alt="Glen Dongo Stream Output" width="100%" /> | <img src="docs/screenshots/appearance-light.png" alt="Glen Dongo Appearance Light Sky" width="100%" /> |

| Aksesoris Karakter · 6 Kategori (37 Item) | Combo Aksesoris Live (`Main`) |
| :---: | :---: |
| <img src="docs/screenshots/accessories.png" alt="Glen Dongo Aksesoris Karakter v2" width="100%" /> | <img src="docs/screenshots/main-combo.png" alt="Glen Dongo Main Tab - Combo Aksesoris" width="100%" /> |

| Halaman About & Info Sistem Live | Stream Output · Chroma Key & Preset Resolusi |
| :---: | :---: |
| <img src="docs/screenshots/about.png" alt="Glen Dongo About" width="100%" /> | <img src="docs/screenshots/stream-output.png" alt="Glen Dongo Stream Output" width="100%" /> |

---

## Fitur Utama

| Kategori | Detail |
| :--- | :--- |
| **DirectShow Virtual Camera** | Muncul sebagai **`Glen Dongo Virtual Camera`** langsung di Windows dan TikTok LIVE Studio tanpa OBS. |
| **Multi-Resolusi & FPS** | Preset `9:16` (`720×1280`, `1080×1920`) dan `16:9` (`1280×720`, `1920×1080`) di `30` atau `60 FPS`. |
| **Reaksi & Ekspresi Otomatis** | Gaya ketuk **Palu** atau **Tangan**, ekspresi otomatis (`W`/`A` kaget, `S`/`D` ketawa, `Space` ketiban palu), plus gerak & klik mouse. |
| **Keyboard Ringkas Fleksibel** | Arah huruf **Tegak** atau **Terbalik** (gaya Bongo Cat), posisi keyboard **Kiri** atau **Kanan**, dengan efek tekan & nyala keycap presisi. |
| **Aksesoris Tersinkron (37 Item)** | **6 kategori** — **Topi** (13 model, auto-sembunyi saat `Space`), **Headset** (7), **Kacamata** (5), **Masker** (6), **Sayap** (2 di belakang badan), **Lainnya** (Tanduk Iblis, Kilau Bintang, Pita Merah, Teru Bozu), plus upload **PNG kustom offline**. |
| **Tema & Personalisasi** | Mode **Terang** & **Gelap (Warm Moss)**, 4 warna aksen (**Tangerine**, **Matcha**, **Sky**, **Plum**), **Mirror Karakter**, kecepatan animasi, dan opacity. |
| **Performa Ringan** | Compositor native Rust tanpa kirim frame lewat IPC Tauri, berhenti merender saat diam, dan menutup bersih tanpa proses tersisa. |

### Performa Terukur

| Kondisi | RAM | CPU (1-core) |
| :--- | :---: | :---: |
| App terbuka, Virtual Camera mati (diam) | `~28 MB` | `~0%` |
| Virtual Camera `720×1280` aktif (diam) | `~54–56 MB` | `0%` |
| Virtual Camera `720×1280` aktif (mengetik) | `~54–56 MB` | `~22–28%` |
| Virtual Camera `1080×1920` / `1920×1080` aktif (diam) | `~71–77 MB` | `~0%` |

---

## Instalasi & Sambung ke TikTok LIVE Studio

1. Unduh installer **`Gelndongo.by.c.v2.1.exe`** dari halaman [**GitHub Releases terbaru**](https://github.com/Chaerlyn05/glen-dongo/releases/latest) *(Windows 10/11 64-bit)*.
2. Jalankan installer — tidak meminta hak Administrator saat instalasi (`currentUser`), dan `glen_dongo_vcam.dll` otomatis terpasang di sebelah `glen-dongo.exe`.
3. Buka **Glen Dongo**, masuk ke tab **Stream Output**, lalu klik **Pasang Kamera Virtual** *(akan muncul prompt UAC resmi Windows untuk mendaftarkan DirectShow filter via `regsvr32`)*.
4. Pilih format output (`9:16` atau `16:9`, `720p` atau `1080p`, `30` atau `60 FPS`), lalu klik **Start Virtual Cam**.
5. Di **TikTok LIVE Studio**:
   - Pilih **Add Source → Camera / Video Capture Device → `Glen Dongo Virtual Camera`**.
   - Aktifkan penghapus latar hijau (**Chroma Key**) untuk menghilangkan latar `#00B140`.

> [!TIP]
> Jika Anda mengganti resolusi atau FPS ketika TikTok LIVE Studio sedang terbuka, **restart TikTok LIVE Studio** agar daftar preset kamera yang baru terbaca.

> [!NOTE]
> Installer rilis indie ini belum menggunakan *code signing certificate* berbayar. Bila Windows SmartScreen menampilkan peringatan *"Windows protected your PC"*, klik **More info → Run anyway**.

---

## Privasi & Keamanan

> [!IMPORTANT]
> Glen Dongo berjalan **100% offline** — tanpa koneksi internet, tanpa telemetri, tanpa penyimpanan riwayat ketikan, dan tanpa file log input.

Hanya tombol di dalam allowlist berikut yang dikenali oleh global input hook:

`1` `2` `3` `4` &nbsp;·&nbsp; `W` `A` `S` `D` &nbsp;·&nbsp; `Z` `X` `C` &nbsp;·&nbsp; `SHIFT` `CTRL` `ALT` `SPACE` &nbsp;·&nbsp; *Klik & gerak mouse*

Semua tombol lain di luar daftar tersebut otomatis diruntuhkan menjadi sinyal umum (`other`) **tanpa identitas tombol**. Pengaturan aplikasi disimpan lokal di `%APPDATA%\GlenDongo\settings.json`.

---

## Arsitektur Singkat

```mermaid
flowchart LR
    A["Global Input Hook<br/>(allowlist 15 tombol + mouse)"] --> B["Rust Native Compositor<br/>(tiny-skia, max 30/60 FPS)"]
    A --> C["WebView2 UI<br/>(TypeScript + SVG Preview)"]
    B --> D["Shared Memory<br/>(GDVC, zero-IPC frames)"]
    D --> E["glen_dongo_vcam.dll<br/>(DirectShow Filter)"]
    E --> F["TikTok LIVE Studio<br/>/ App Streaming"]
```

---

## Pengembangan Lokal

**Prasyarat:**
- Windows 10/11 64-bit
- [Node.js](https://nodejs.org/) 20+
- [Rust](https://www.rust-lang.org/) (toolchain MSVC) + Visual Studio Build Tools (C++)
- WebView2 Runtime

```powershell
# 1. Install dependency frontend
npm install

# 2. (Opsional) Rebuild DirectShow Virtual Camera DLL dari x64 Native Tools Command Prompt
cd vcam-dll && build.bat && cd ..

# 3. Jalankan unit test Rust
cargo test --offline --manifest-path src-tauri/Cargo.toml

# 4. Build aplikasi + installer Windows NSIS
npx tauri build
```

**Struktur folder utama:**

```text
.
├── src/                    # Frontend TypeScript (UI, preview stage, aksesoris SVG, tema)
├── public/                 # Font OFL offline (Fredoka & Nunito), layer PNG/JSON, & 37 sprite aksesoris 2x
├── src-tauri/src/          # Backend Rust (input_hook, settings, vcam, vcam_render, acc_sprites)
├── vcam-dll/               # Source C++ DirectShow Virtual Camera filter + DLL hasil build
└── docs/screenshots/       # Dokumentasi visual aplikasi
```

---

## Troubleshooting & FAQ

<details>
<summary><strong>Resolusi 1080p atau 60 FPS tidak muncul di TikTok LIVE Studio</strong></summary>
<br />
Tutup sepenuhnya TikTok LIVE Studio (termasuk dari system tray), pastikan versi terbaru <strong>Glen Dongo</strong> sudah terpasang dan DLL telah didaftarkan ulang lewat tombol <strong>Hapus kamera virtual → Pasang Kamera Virtual</strong> di tab <strong>Stream Output</strong>, lalu buka kembali TikTok LIVE Studio.
</details>

<details>
<summary><strong>Virtual Camera tidak terdeteksi setelah memindahkan folder / menghapus hasil build</strong></summary>
<br />
Buka tab <strong>Stream Output</strong>, klik <strong>Hapus kamera virtual</strong>, lalu klik <strong>Pasang Kamera Virtual</strong> kembali agar registrasi Windows menunjuk ke lokasi <code>glen_dongo_vcam.dll</code> yang aktif.
</details>

<details>
<summary><strong>Cara mencopot (uninstall) Glen Dongo beserta Virtual Camera dengan bersih</strong></summary>
<br />
Sebelum melakukan uninstall aplikasi lewat <em>Windows Settings → Apps</em>, buka tab <strong>Stream Output</strong> di Glen Dongo dan klik <strong>Hapus kamera virtual</strong> agar entri DirectShow di registry ikut terhapus dengan bersih.
</details>

<details>
<summary><strong>Kenapa latar hijau Chroma Key dipakai dan bukan transparansi langsung?</strong></summary>
<br />
Driver Virtual Camera DirectShow standar Windows (<code>BGR24</code>) tidak membawa kanal transparansi (alpha). Karena itu Glen Dongo memakai latar hijau chroma <code>#00B140</code> secara default (atau warna polos / gambar sendiri) untuk dihapus menggunakan fitur Chroma Key di aplikasi streaming.
</details>

---

## Kredit Tipografi & Inspirasi

- Tipografi **Fredoka** dan **Nunito** di bawah **SIL Open Font License 1.1** (dibundel offline di `public/fonts/`).
- Terinspirasi dari mekanika interaktif ala **Bongo Cat**, dengan seluruh kode aplikasi, renderer Virtual Camera, dan aset karakter khusus untuk **Glen Dongo**.
