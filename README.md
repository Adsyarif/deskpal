# DeskPal

DeskPal adalah pendamping desktop untuk Windows. Karakter tinggal di overlay transparan di atas layar dan mengingatkan kamu soal tugas, minum, makan, istirahat, dan bergerak.

Dibangun dengan Tauri 2, Rust, SQLite, dan Svelte 5.

## Instalasi

1. Buka [Releases](https://github.com/Adsyarif/deskpal/releases) dan unduh salah satu:
   - `DeskPal_<versi>_x64-setup.exe` (installer NSIS, disarankan), atau
   - `DeskPal_<versi>_x64_en-US.msi`.
2. Jalankan installer.
3. Installer belum ditandatangani Authenticode, jadi Windows SmartScreen mungkin menampilkan peringatan. Klik **More info → Run anyway**.

Butuh Windows 10/11 dengan WebView2 (sudah ada di Windows 11).

## Mulai pertama kali

Saat pertama dibuka, DeskPal menjalankan onboarding singkat (sekitar 2 menit):

1. Seret karakter ke posisi yang kamu suka.
2. Buat tugas pertama.
3. Pilih persona (gaya bicara karakter) dan role (jenis pengingat yang aktif).

Setelah itu karakter tetap di layar. Area di luar tubuh karakter tembus klik, jadi kamu tetap bisa memakai aplikasi lain di bawahnya.

## Ikon tray

Semua kontrol utama ada di ikon DeskPal pada system tray (pojok kanan bawah):

| Menu | Fungsi |
|------|--------|
| Snooze 30 / 60 / 120 menit, Snooze off | Tunda pengingat sementara |
| Tampilkan/sembunyikan karakter | "Boss key", sembunyikan semua overlay |
| Mute | Matikan semua suara |
| Jeda pengingat | Hentikan pengingat sampai diaktifkan lagi |
| Board | Buka papan tugas |
| Settings | Buka pengaturan |
| Quit | Keluar dari DeskPal |

Jika ada hotkey yang bentrok dengan aplikasi lain, muncul item tambahan di bagian atas menu tray yang membuka tab Hotkeys.

## Hotkey bawaan

| Hotkey | Aksi |
|--------|------|
| `Ctrl+Alt+D` | Tampilkan/sembunyikan semua karakter |
| `Ctrl+Alt+B` | Buka Board |
| `Ctrl+Alt+S` | Snooze 30 menit |

Ubah di **Settings → Hotkeys**. Setiap hotkey wajib memakai modifier (Ctrl, Alt, Shift, atau Win).

## Board (tugas)

Board berisi tugas dalam bentuk sticky note:

- Buat, ubah, selesaikan, dan seret kartu tugas.
- Isi waktu mulai dan deadline. Karakter akan mengingatkan saat tugas dimulai, saat deadline mendekat, dan saat terlambat.
- Filter tugas berdasarkan tag, lalu ekspor ke Markdown atau CSV.

Urutan prioritas pengingat: terlambat, deadline dekat, tugas dimulai, wellbeing (minum/makan/istirahat/bergerak), lalu perencanaan harian.

## Settings

| Tab | Isi |
|-----|-----|
| General | Bahasa (Indonesia/English), volume, mute, aturan wellbeing, cek update |
| Builders | Buat persona dan role kustom. Persona dan role bawaan hanya bisa dibaca |
| Packs | Impor dan hapus paket karakter |
| Hotkeys | Ubah hotkey global |
| Backup | Ekspor dan impor backup data |

Pengingat wellbeing otomatis berhenti saat kamu tidak aktif (idle) atau layar terkunci.

## Paket karakter

DeskPal membawa satu karakter bawaan (`pal_classic`, sprite 2D). Kamu bisa mengimpor paket lain lewat **Settings → Packs → Import** dalam bentuk file `.zip`.

Paket berisi `manifest.json` dan aset. Renderer yang didukung:

- `sprite`: sprite sheet PNG. Contoh lengkap ada di [public/packs/pal_classic/manifest.json](public/packs/pal_classic/manifest.json).
- `gltf`: model 3D `.glb` (boleh bukan manusia, misalnya hewan atau maskot).
- `vrm`: avatar humanoid `.vrm`.
- `live2d`: model Live2D Cubism 3/4. Butuh Cubism Core yang kamu unduh sendiri. Lihat [docs/LIVE2D.md](docs/LIVE2D.md).

Paket divalidasi sebelum dipasang: path berbahaya ditolak, ukuran gambar dan model dibatasi, dan audio yang rusak atau terlalu panjang dibuang (paket tetap jalan tanpa suara).

## Backup

**Settings → Backup → Export** membuat file `.zip` berisi database dan checksum SHA-256.

Saat **Import**, DeskPal memeriksa checksum, integritas database, dan versi skema. Data lama disimpan dulu, dan dipulihkan otomatis jika impor gagal.

## Lokasi data

- Database: `%APPDATA%\app.deskpal.desktop\deskpal.db`
- Paket karakter: `%APPDATA%\app.deskpal.desktop\packs\`

## Pengembangan

Kebutuhan: Node 22, Rust stable (MSVC), dan WebView2.

```powershell
npm install
npm run tauri dev
```

Cek sebelum commit:

```powershell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm run lint
npm test
```

Cara rilis ada di [docs/RELEASE.md](docs/RELEASE.md).
