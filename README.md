<div align="center">

# Kalam كلام

**Rekaman aman, siaran tenang.**

Aplikasi operator kajian untuk Windows — rekam lokal, edit, lalu siarkan.

[![Written in Rust](https://img.shields.io/badge/Written_in-Rust-DEA584?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Tauri 2](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)](https://tauri.app/)
[![Platform Windows](https://img.shields.io/badge/Platform-Windows-0078D6?logo=windows&logoColor=white)](#unduh--pasang)
[![Release](https://img.shields.io/github/v/release/AarsyDesign/kalam?label=Release)](https://github.com/AarsyDesign/kalam/releases/latest)
[![License MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)

[Unduh](#unduh--pasang) · [Fitur](#fitur) · [Tangkapan layar](#tangkapan-layar) · [FFmpeg](#ffmpeg-pendamping) · [Changelog](CHANGELOG.md) · [Bangun dari sumber](#bangun-dari-sumber) · [Kontribusi](#kontribusi)

</div>

Kalam ditulis dalam **Rust** — inti audio, hub cabang, klien Icecast,
editor rekaman, dan pemeriksa update adalah Rust native — dengan
antarmuka **Tauri 2**. Satu aplikasi ringan untuk operator kajian:
merekam kajian secara lokal, memutar dan mengedit hasilnya, lalu
menyiarkannya ke tujuan streaming tanpa berpindah-pindah aplikasi.

Prinsip utamanya: **rekaman lokal tidak boleh berhenti atau rusak karena
jaringan.** Internet putus, stream menyambung ulang sendiri, rekaman tetap
jalan. Setiap tujuan siaran adalah cabang independen — satu tujuan mati
tidak menjatuhkan rekaman lokal maupun tujuan lain.

## Unduh & pasang

Unduh versi terbaru dari halaman rilis:

**https://github.com/AarsyDesign/kalam/releases/latest**

| Berkas | Untuk siapa |
|---|---|
| `Kalam_x.y.z_x64-setup.exe` | **Installer (disarankan)** — terpasang per pengguna tanpa hak admin, muncul di Start Menu, bisa dihapus lewat Settings → Apps |
| `kalam.exe` | Portabel — klik dua kali langsung jalan, tanpa dipasang |

Cara pasang:

1. Unduh `Kalam_x.y.z_x64-setup.exe` dari rilis terbaru.
2. Klik dua kali, pilih bahasa installer (Indonesia/English), ikuti wizard.
3. Buka **Kalam** dari Start Menu.

Karena installer belum ditandatangani sertifikat berbayar, Windows
SmartScreen mungkin menampilkan peringatan "Unknown publisher" — klik
**More info**, lalu **Run anyway**. WebView2 diunduh otomatis oleh
installer bila belum ada di Windows.

Saat dibuka, Kalam memeriksa rilis terbaru dari repo ini sekali di
latar belakang dan menampilkan pemberitahuan bila ada versi baru;
tombol **Pengaturan → Periksa Update** juga tetap ada. Tidak ada
yang diunduh atau dipasang tanpa klik operator.

> README ini mengikuti cabang `main`. Rilis yang bisa diunduh dapat
> tertinggal dari fitur terbaru di `main`; [CHANGELOG.md](CHANGELOG.md)
> mencatat perubahan tiap versi, termasuk yang belum dirilis, dan
> catatan tiap rilis diambil dari sana.

## Status terkini

Rilis terbaru **v0.3.2** (20 Desember 2026), update patch dari
v0.3.1: pemberitahuan update otomatis saat aplikasi dibuka,
dan tampilan jauh lebih ringan di GPU terintegrasi. Update
bisa dipasang dari pemberitahuan atau pemeriksa update di
dalam aplikasi. Rinciannya di bagian **0.3.2** pada
[CHANGELOG.md](CHANGELOG.md).

Batas jujurnya: Kalam terbukti jalan di Windows pemelihara,
teruji lokal ke server tiruan, dan RTMP Telegram sudah diuji
operator ke berbagai output channel — keluar dari tampilan live
di akun utama tidak menutup live channel, karena Kalam tetap
terkoneksi sebagai pendengar selama sesi RTMP menyala. Tetapi
**belum teruji siaran ke AzuraCast dan Shoutcast DNAS
sungguhan** dan **belum teruji penuh di laptop pondok**. Sampai uji lapangan itu
selesai, Kalam layak uji terbatas dengan operator teknis
mendampingi, belum untuk diandalkan live kajian tanpa pendamping.

## Fitur

| Fitur | Status |
|---|---|
| Rekam lokal ke folder pilihan operator (bawaan `Documents/Kalam/rekaman`, bisa diganti lewat Pengaturan; rekaman lama tidak dipindah otomatis) dengan pilihan format **M4A AAC 128 kbps (bawaan, ±58 MB/jam)**, MP3 128 kbps (±58 MB/jam), FLAC tanpa hilang kualitas (±310 MB/jam), atau WAV penuh (±690 MB/jam, jalan tanpa FFmpeg), pilihan perangkat input (mic bawaan laptop atau receiver wireless yang terbaca Windows), level meter langsung, penanda bab saat merekam | ✅ Berfungsi, terbukti di Windows |
| Pemutaran rekaman di aplikasi: putar, jeda, lompat posisi, dari daftar arsip maupun bar pemutar bawah | ✅ Berfungsi |
| Tujuan siaran **Icecast** bernama bebas (misalnya AzuraCast): host, port, mount, username source/DJ, kata sandi, bitrate MP3 32–192 kbps, reconnect otomatis bertahap | ✅ Teruji lokal, belum teruji live ke server sungguhan |
| Tujuan siaran **RTMP multi-stream** bernama bebas (misalnya Telegram): banyak tujuan sekaligus dari suara yang sama, alamat server, Stream Key, bitrate audio mulai 32 kbps, poster JPG/PNG atau poster bawaan dengan **pratinjau gambar** setelah dipilih | ✅ Teruji lokal dan diuji operator ke berbagai output Telegram; keluar dari tampilan live akun tidak menutup live channel selama Kalam terkoneksi sebagai pendengar |
| Cabang independen per tujuan: satu tujuan mati tidak menjatuhkan rekaman maupun tujuan lain | ✅ Berfungsi |
| Dua bahasa: Indonesia dan Arab (RTL penuh), diganti dari Pengaturan, pilihan tersimpan | ✅ Berfungsi |
| FFmpeg essentials **dibundel** bersama Kalam: installer punya halaman pilihan komponen (Kalam wajib, FFmpeg tercentang bawaan dan bisa dimatikan, pilihan tersimpan untuk update berikutnya), exe portabel didampingi `ffmpeg.exe`; tombol pasang winget tetap jadi cadangan | ✅ Berfungsi |
| Panel **Tentang** di Pengaturan: versi, Written in Rust, pengembang Aarsy Digital Media, tautan repo dan rilis, lisensi ringkas | ✅ Berfungsi |
| Rahasia aman: kata sandi source dan Stream Key diisi operator di aplikasi, tersimpan di Windows Credential Manager, tidak pernah ditulis di repo/log/berkas pengaturan, tidak ditampilkan lagi | ✅ Berfungsi |
| Tujuan siaran **Shoutcast DNAS 1 dan 2**: host, port pendengar (sumber otomatis ke port di atasnya), Stream ID, login DJ opsional atau kata sandi sumber saja, bitrate MP3 32–192 kbps, metadata judul kajian terkirim dan diperbarui saat judul berubah, menunggu dengan status jelas bila stream masih dipakai putaran harian | ✅ Teruji lokal ke DNAS tiruan, belum teruji live ke server sungguhan |
| SRT | 🛠 Struktur siap, mesin belum aktif, tombol menolak dengan jujur |
| Editor rekaman M4A/MP3/FLAC/WAV: waveform asli, potong awal/akhir, fade, normalisasi, penanda bab tersimpan bersama rekaman, ekspor WAV baru dan MP3 bertag judul/pemateri/tanggal (FFmpeg pendamping) | ✅ Berfungsi, berkas asli tidak ditimpa |
| Transkrip **catatan kajian** bahasa Indonesia lokal sesudah rekaman selesai (whisper.cpp + model whisper-small-id): panel Transkrip di dock, catatan bisa diedit, bab mengikuti penanda sesi, tersimpan di samping rekaman, ekspor dokumen teks; model ±264 MB dan mesin ±9 MB **tidak ikut installer**, hanya dipasang lewat tombol **Pasang Model** atas persetujuan operator dengan verifikasi checksum SHA-256 terhadap sumber resmi, bisa dibatalkan dan dihapus lagi; potongan bahasa Arab tertulis Latin sebisanya dan wajib diperiksa sebelum dibagikan | ✅ Teruji lokal, model dan mesin asli terbukti terunduh dan lolos verifikasi checksum; pemasangan di Windows operator menunggu bukti akhir |
| Jalur gagal jujur: tujuan gagal fatal bisa dimulai lagi tanpa restart, status live hanya setelah aliran terbukti terkirim (watchdog menurunkan cabang yang diam), rekaman gagal di tengah berhenti dengan pesan jelas dan membuka kunci tampilan, cek ruang disk sebelum dan selama rekaman | ✅ Teruji lokal, belum teruji live ke server sungguhan |
| Tampilan kaca ringan di GPU terintegrasi: latar foto statis, blur kaca diperkecil, animasi berhenti saat jendela tidak aktif | ✅ Diperbaiki di `main`, bukti akhir Task Manager di Windows operator |
| Terjadwal | 🛠 Pratinjau belum berfungsi, berlabel jelas |

Nama tujuan siaran ditentukan operator mengikuti server yang dicolok —
tidak terkunci satu merek. Keadaan kosong jujur: tidak ada data contoh
palsu di aplikasi.

## Tangkapan layar

| Live & Rekam (Indonesia) | Pengaturan (Indonesia) |
|---|---|
| ![Live dan Rekam](docs/screenshots/live-indonesia.jpg) | ![Pengaturan](docs/screenshots/pengaturan-indonesia.jpg) |

| Rekaman (Indonesia) | Live & Rekam (Arab, RTL) |
|---|---|
| ![Rekaman](docs/screenshots/rekaman-indonesia.jpg) | ![Live Arab RTL](docs/screenshots/live-arab.jpg) |

## FFmpeg pendamping

Rekaman WAV, pemutaran, dan ekspor WAV hasil edit dari sumber WAV
jalan tanpa FFmpeg. Untuk format rekaman **M4A/MP3/FLAC**, **siaran**
Icecast/Shoutcast/RTMP, dan **ekspor MP3** dari editor, Kalam
memakai FFmpeg — dan sekarang **dibundel sekalian**, jadi sekali
pasang langsung bisa siaran tanpa memasang apa pun lagi:

- **Installer** punya halaman pilihan komponen: **Kalam (wajib)** dan
  **FFmpeg pendamping** yang tercentang bawaan. Operator yang sudah
  punya FFmpeg sendiri boleh mematikannya; pilihan itu tersimpan dan
  dihormati update berikutnya, termasuk pemasangan pasif/senyap.
- **Exe portabel** didampingi `ffmpeg.exe` dan `LICENSE-FFmpeg.txt`
  dalam zip yang sama; ekstrak semuanya ke satu folder.
- Yang dibundel adalah FFmpeg **essentials** resmi Gyan (versi dipin,
  checksum SHA-256 diverifikasi saat build oleh
  `scripts/unduh-ffmpeg.ps1`), berlisensi GPLv3 — teks lisensinya
  ikut terpasang sebagai `LICENSE-FFmpeg.txt` di samping `kalam.exe`,
  atribusi lengkap di [docs/ATRIBUSI.md](docs/ATRIBUSI.md).

Kalam mencari FFmpeg bawaan di samping `kalam.exe` lebih dulu, lalu
`KALAM_FFMPEG`, folder data `Kalam\tools`, hasil pasang winget, dan
PATH. Bila komponen FFmpeg dimatikan atau berkas bawaan hilang,
panel FFmpeg di Pengaturan tetap menyediakan tombol **Pasang FFmpeg**
satu klik lewat winget resmi Windows (paket Gyan.FFmpeg) sebagai
cadangan, dan jalan manualnya:

```powershell
winget install --id Gyan.FFmpeg -e
```

Status FFmpeg tampil di Pengaturan, termasuk keterangan **bawaan**
bila yang dipakai adalah bundel Kalam. Tanpa FFmpeg tujuan siaran,
format rekaman M4A/MP3/FLAC, dan ekspor MP3 menolak mulai dengan
alasan yang jelas, sedangkan rekaman WAV tetap jalan. Rincian:
[docs/SIARAN.md](docs/SIARAN.md).

## Cara kerja

```text
Mic wireless -> receiver -> laptop
        |
Capture audio (cpal + WASAPI) -> hub audio -> level meter
        |-- Rekaman lokal: M4A/MP3/FLAC/WAV di folder pilihan operator
        |-- Editor: waveform, potong, fade, normalisasi, ekspor WAV/MP3
        |-- Transkrip catatan sesudah selesai: whisper.cpp lokal,
        |   model dipasang hanya bila operator ingin memakai
        |-- Tujuan Icecast bernama bebas: MP3 32-192 kbps, reconnect
        |-- Tujuan Shoutcast DNAS 1/2: MP3 + metadata judul live
        `-- Tujuan RTMP bernama bebas (banyak sekaligus): AAC + poster
```

Kenapa Rust: capture audio native lewat cpal + WASAPI cukup untuk rekaman
berjam-jam di laptop pondok biasa, paket kecil (exe sekitar 18 MB), tanpa
runtime tambahan. Bukan web app — browser tidak bisa koneksi Icecast/RTMP
mentah dan rapuh untuk rekaman panjang.

## Bangun dari sumber

Butuh Rust stable dan dependensi Tauri 2 untuk Windows (WebView2,
Build Tools). Installer membundel FFmpeg essentials, jadi unduh dulu
FFmpeg-nya (versi dipin, checksum diverifikasi skrip) — tanpa langkah
ini bundel NSIS dari clone segar gagal karena berkas FFmpeg belum ada:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/unduh-ffmpeg.ps1
cd src-tauri
npx -y @tauri-apps/cli@2 build --bundles nsis
```

Hasilnya installer di `target/release/bundle/nsis/` dan exe portabel di
`target/release/kalam.exe`. Repo ini juga membangun keduanya otomatis
lewat GitHub Actions pada setiap push ke `main`.

Uji logika inti:

```powershell
cargo test --workspace
```

## Dokumen

- [CHANGELOG.md](CHANGELOG.md) — perubahan tiap versi, termasuk yang belum dirilis
- [docs/SIARAN.md](docs/SIARAN.md) — tujuan siaran generik, protokol, FFmpeg pendamping
- [docs/UPDATE.md](docs/UPDATE.md) — pemeriksa update dan rilis
- [docs/TAHAP1.md](docs/TAHAP1.md) — aplikasi Tauri: yang berfungsi, langkah uji
- [docs/ARSITEKTUR.md](docs/ARSITEKTUR.md) — pipeline dan modul Rust
- [docs/RENCANA.md](docs/RENCANA.md) — rencana tahap pengembangan
- [docs/ATRIBUSI.md](docs/ATRIBUSI.md) — atribusi pihak ketiga

## Kontribusi

Kalam terbuka untuk kontribusi: laporan bug, usulan fitur, perbaikan
dokumentasi, pemeriksaan bahasa Arab, uji di laptop pondok sungguhan,
dan kode. Arsyad ([@AarsyDesign](https://github.com/AarsyDesign))
adalah pemelihara proyek dan penentu akhir arah produk; setiap
perubahan ditinjau dan disetujui beliau sebelum masuk.

Sebelum mulai, baca **[CONTRIBUTING.md](CONTRIBUTING.md)** — cara
membangun dan menguji, gaya commit, aturan rahasia yang tidak pernah
boleh masuk repo, dan arah produk yang tidak bisa ditawar: rekaman
lokal selalu jalan, tujuan siaran generik tanpa hardcode merek, dan
antarmuka dua bahasa Indonesia–Arab. Semua yang terlibat mengikuti
[CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).

Tugas kecil untuk awal ditandai label `good first issue`. Untuk
perubahan besar, buka issue dulu supaya searah sebelum menulis kode.

## Lisensi

Kode Kalam berlisensi [MIT](LICENSE).

Logo كلام memakai font **Hayyakum Allah Taweel (Bold)**. Judul Arab
memakai Hayyakum, teks biasa Arab **Readex Pro**, teks Indonesia
**Plus Jakarta Sans**. Ketiganya berlisensi **SIL Open Font License
1.1**: boleh dipakai dan didistribusikan bersama aplikasi, termasuk
komersial, selama pemberitahuan copyright dan teks lisensi disertakan.
Teks lisensi Hayyakum ada di `app/fonts/OFL-Hayyakum.txt`. FFmpeg essentials yang dibundel
berlisensi **GPLv3**; teks lisensinya ikut terpasang sebagai
`LICENSE-FFmpeg.txt` di samping `kalam.exe`. Seluruh
atribusi pihak ketiga (FFmpeg, font, ikon Lucide, foto Unsplash) dikumpulkan di
[docs/ATRIBUSI.md](docs/ATRIBUSI.md); ringkasannya tampil di panel
Tentang pada Pengaturan.

---

Nama resmi sejak 15 Desember 2026: **Kalam** (sebelumnya SiarKajian;
repo GitHub kini bernama `AarsyDesign/kalam`). Folder rekaman lama `Documents/SiarKajian`
otomatis diganti nama menjadi `Documents/Kalam` pada jalan pertama,
rekaman lama tidak hilang.

Yang tidak dibuat: DAW lengkap, multitrack, efek studio, mixer rumit.
Fokusnya alat operator kajian, bukan aplikasi produksi musik.
