# DeskPal 🌱

**DeskPal** (desk + pal, "teman di meja"): teman kecil yang selalu menemanimu di depan komputer, saat kerja, capek, main game, senang, atau apa pun aktivitasmu.

Maskot 3D kecil yang tinggal di desktop Windows. Jendelanya transparan, selalu di atas jendela lain,
dan area kosong di sekitar karakter **tembus klik** (kamu tetap bisa klik aplikasi di belakangnya).

## Mulai cepat (VS Code)

Butuh [Node.js](https://nodejs.org) versi 20 ke atas (pilih versi LTS) dan [Git](https://git-scm.com) bila nanti mau ke GitHub.

0. **Sekali saja:** ganti nama folder `vscode-config` menjadi `.vscode` (pakai titik di depan).
   Isinya pengaturan editor, tugas `npm`, dan konfigurasi debug untuk VS Code.
1. Buka VS Code → **File → Open Folder…** → pilih `D:\Work\deskpal`.
2. Buka terminal di VS Code (**Terminal → New Terminal**), lalu jalankan:

```bash
npm install      # sekali saja, mengunduh dependensi ke folder node_modules
npm start        # membangun tampilan lalu menjalankan aplikasi
```

3. Untuk membuat versi yang bisa dibagikan:

```bash
npm run dist     # hasilnya: release/DeskPal-0.1.0-win.zip
```

Di VS Code juga ada:
- **Terminal → Run Task…** → `npm: start`, `npm: dist`, atau `npm: build:renderer`.
- **Run and Debug (F5)** → "Jalankan DeskPal (debug)": menjalankan aplikasi dengan debugger untuk `src/main.js`.

Setelah mengubah file di `src/renderer/`, tutup aplikasi lalu jalankan `npm start` lagi
(tampilan dibundel ulang oleh esbuild setiap kali start).

## Struktur proyek

| File | Isi |
|---|---|
| `src/main.js` | Proses utama Electron: jendela, tray, menu klik kanan, simpan pengaturan |
| `src/preload.js` | Jembatan aman antara proses utama dan tampilan |
| `src/index.html` | Halaman tampilan |
| `src/renderer/app.js` | Scene 3D, tembus klik per piksel, drag, reaksi klik, balon ucapan |
| `src/renderer/mochi.js` | Karakter bawaan "Mochi" |
| `src/renderer/vrmAvatar.js` | Pemuat model VRM + animasi prosedural |
| `src/renderer/anim.js` | Animasi santai (napas, kedip, melirik) |
| `assets/` | Ikon aplikasi dan tray |
| `build/` | Hasil bundel tampilan (dibuat otomatis, tidak masuk Git) |
| `release/` | Hasil `npm run dist` (dibuat otomatis, tidak masuk Git) |

Teknologi: Electron, three.js, @pixiv/three-vrm (lisensi MIT), esbuild, electron-builder.

## Cara pakai aplikasinya

| Aksi | Hasil |
|---|---|
| Klik kiri karakter | Karakter bereaksi (melompat, melambai, dll.) dan bicara |
| Tahan & geser karakter | Memindahkan karakter ke mana saja |
| Klik kanan karakter | Menu: muat VRM, ukuran, selalu di atas, dll. |
| Ikon di tray (dekat jam) | Klik: sembunyikan/tampilkan. Klik kanan: menu yang sama |

**Model VRM sendiri:** klik kanan karakter → **Muat model VRM…** → pilih file `.vrm` (VRM 0.x atau 1.0).
Model diingat dan dimuat lagi saat aplikasi dibuka. Model gratis bisa dibuat dengan VRoid Studio
(perhatikan lisensi tiap model).

Fitur versi 0.1: jendela transparan & selalu di atas, tembus klik di area kosong, drag (posisi diingat),
animasi santai, reaksi klik + balon ucapan berbahasa Indonesia, pengingat istirahat tiap 45 menit,
ukuran kecil/sedang/besar, opsi jalan otomatis saat Windows menyala.

Pengaturan disimpan di `%APPDATA%\DeskPal\pengaturan.json`.

Saat menjalankan `DeskPal.exe` hasil build, Windows mungkin menampilkan "Windows protected your PC".
Klik **More info → Run anyway**; ini wajar karena aplikasinya belum ditandatangani.

## Mengganti nama aplikasi

Nama muncul di tempat berikut. Ganti semuanya sekaligus (di VS Code: **Ctrl+Shift+H**, cari `DeskPal` dan `deskpal`):

- `package.json`: `name`, `productName`, `build.appId`, `build.productName`
- `package-lock.json`: dua baris `"name"` di atas (atau hapus file ini lalu jalankan `npm install` lagi)
- `src/index.html`: `<title>`
- `src/main.js`: judul kotak pesan error dan tooltip tray
- `README.md`

Catatan: folder pengaturan di `%APPDATA%` ikut berganti nama, jadi pengaturan lama tidak terbawa otomatis.

## Ke GitHub (nanti)

```bash
git init
git add .
git commit -m "Versi awal DeskPal"
```

Lalu buat repositori baru di GitHub dan ikuti petunjuk "push an existing repository" di sana.
`.gitignore` sudah menyiapkan agar `node_modules/`, `build/`, dan `release/` tidak ikut terunggah.
