<p align="center">
  <img src="src-tauri/icons/128x128.png" alt="Glen Dongo Logo" width="96" height="96" />
</p>

<h1 align="center">Glen Dongo</h1>

<p align="center">
  Desktop companion interaktif ala Bongo Cat untuk live streaming di Windows, lengkap dengan <strong>DirectShow Virtual Camera</strong> native yang ringan, tajam, dan 100% offline.
</p>

## Fitur Utama

- **DirectShow Virtual Camera (`Glen Dongo Virtual Camera`)** — langsung dikenali di TikTok LIVE Studio dan aplikasi streaming berbasis DirectShow tanpa OBS.
- **Resolusi & FPS Fleksibel** — `9:16` (`720×1280`, `1080×1920`) dan `16:9` (`1280×720`, `1920×1080`) pada `30` atau `60 FPS`.
- **Compositor Native Rust (`tiny-skia`)** — frame dirender langsung di Rust tanpa mengirim frame penuh lewat IPC Tauri (~28 MB RAM idle, ~56 MB RAM / 0% CPU saat VCam diam).
- **Reaksi Keyboard & Mouse Real-Time** — pilihan gaya ketuk **Palu** / **Tangan**, ekspresi otomatis (`W`/`A` kaget, `S`/`D` ketawa, `Space` ketiban palu), arah huruf **Tegak** / **Terbalik**, dan posisi keyboard **Kiri** / **Kanan**.
- **Aksesoris Karakter Sinkron** — topi (Beanie, Mahkota, Telinga Kucing), headset (Gaming, Matcha), serta upload PNG kustom offline dengan pengaturan posisi `X/Y`, ukuran, dan layer (`Depan`/`Belakang`).
- **Tampilan Fleksibel** — mode **Terang** & **Gelap (Warm Moss)**, 4 warna aksen (**Tangerine**, **Matcha**, **Sky**, **Plum**), serta **Mirror Karakter**.

## Privasi & Keamanan

> [!IMPORTANT]
> Glen Dongo berjalan **100% offline** tanpa koneksi internet, analitik, atau logging input.

Hanya tombol dalam allowlist berikut yang dikenali:
`W` `A` `S` `D` `Z` `X` `C` `1` `2` `3` `4` `Shift` `Ctrl` `Alt` `Space` (serta klik & gerak mouse). Tombol lain hanya menghasilkan sinyal ketukan umum tanpa identitas tombol.

## Instalasi & Pemakaian (Windows 10/11 64-bit)

1. Jalankan installer `Glen Dongo_0.1.0_x64-setup.exe`.
2. Buka **Glen Dongo**, masuk ke tab **Stream Output**, lalu klik **Pasang Kamera Virtual** (menggunakan prompt UAC resmi Windows untuk mendaftarkan `glen_dongo_vcam.dll`).
3. Klik **Start Virtual Cam**.
4. Di TikTok LIVE Studio, pilih **Add Source → Camera / Video Capture Device → Glen Dongo Virtual Camera**, lalu aktifkan *Chroma Key* untuk menghapus latar hijau `#00B140`.

> [!NOTE]
> Jika Anda mengubah resolusi atau FPS saat TikTok LIVE Studio sedang terbuka, restart TikTok LIVE Studio agar daftar preset baru terbaca. Untuk mencopot kamera virtual, klik **Hapus kamera virtual** di tab **Stream Output**.

## Pengembangan Lokal

Prasyarat:
- Windows 10/11 64-bit
- Node.js 20+
- Rust (toolchain MSVC) + MSVC Build Tools
- WebView2 Runtime

```bash
# Install dependency frontend
npm install

# Build Virtual Camera DirectShow DLL (dari Developer Command Prompt x64)
cd vcam-dll && build.bat && cd ..

# Jalankan unit test Rust
cargo test --offline --manifest-path src-tauri/Cargo.toml

# Build aplikasi + installer Windows NSIS
npx tauri build
```

Hasil build:
- Binary: `src-tauri/target/release/glen-dongo.exe`
- Installer: `src-tauri/target/release/bundle/nsis/Glen Dongo_0.1.0_x64-setup.exe`

## Kredit Tipografi & Inspirasi

- Font **Fredoka** dan **Nunito** (SIL Open Font License 1.1, dibundel offline).
- Terinspirasi dari mekanika interaktif ala Bongo Cat dengan seluruh kode dan aset khusus Glen Dongo.
