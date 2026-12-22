# Phase 2 — Kalam v0.3.4 Kemudahan Operator (spesifikasi, belum dirilis)

Status: disiapkan 22 Desember 2026 sesudah Arsyad memutuskan Phase 1
v0.3.3 langsung dirilis. Dibangun 22 Desember 2026 sebagai v0.3.4
belum dirilis: checklist kesiapan, uji koneksi tanpa live, modal
update detail, panduan operator, sambung ulang terkonfigurasi,
perkiraan loudness, pemulihan draft, dan ekspor/impor profil tanpa
kredensial. Preset DSP Kajian ditunda (butuh uji A/B lapangan).
Phase 2 tidak dirilis publik tanpa kata Arsyad.

## Ruang lingkup sesuai plan

1. Checklist kesiapan satu layar: mic, FFmpeg, tujuan, disk,
   internet; semua hijau sebelum live. Status harus dari pemeriksaan
   nyata, bukan badge karangan. Item gagal menampilkan sebab dan
   langkah perbaikan dalam bahasa Indonesia dan Arab.
2. Uji koneksi tujuan tanpa benar-benar live: uji jangkauan dan
   kredensial tujuan terpilih tanpa membuka stream publik dan tanpa
   merekam. Hasil jujur: berhasil, gagal, atau tidak bisa dipastikan.
3. Modal update lebih detail: versi sekarang ke terbaru, catatan
   ringkas, ukuran unduhan bila tersedia dari manifest, riwayat
   versi yang ditunda. Tidak mengunduh atau memasang diam-diam.
4. Panduan operator satu halaman: urutan live, urutan berhenti,
   troubleshooting umum (mic tidak terbaca, FFmpeg belum ada, disk
   penuh, koneksi putus, clipping).

## Gerbang sebelum build rilis

- Versi dinaikkan ke 0.3.4 di Cargo.toml dan tauri.conf.json.
- Changelog bagian Belum Dirilis diisi pada commit yang sama.
- Keterangan ringkas panel update disiapkan di latest.json.
- Test crate hijau, build Windows sukses.
- Berkas build dikirim ke chat.
- Rilis publik hanya atas kata Arsyad.

## Di luar ruang lingkup

Panel stasiun multi-penyedia, transkrip live, catch-up feedback,
Linux, integrasi PushNotif, code signing. Semua tetap diparkir.

## Pelajaran ShawtLive (dicek 22 Des 2026)
Sumber: https://shawtlive.aiprojek01.my.id/
- Bukan pengganti inti Kalam: tidak ada RTMP/Telegram, tanpa API resmi, relay bersama berisiko kredensial.
- Ide penting yang masuk plan: preset DSP Kajian, loudness/LUFS check, pemulihan draft rekaman setelah crash/refresh, auto-reconnect terkonfigurasi, wake-lock, ekspor/impor profil operator dengan peringatan password.
- ShawtLive hanya contoh referensi, tidak dimasukkan/diintegrasikan ke Kalam atas keputusan Arsyad 22 Des 2026.
- Jangan salin kode GPLv3 ke Kalam MIT tanpa tinjauan lisensi; implementasi ulang ide secara bersih.

## Hasil penilaian ide ShawtLive (22 Des 2026)

- Wake-lock: sudah ada sejak Phase 1 (`SetThreadExecutionState`
  selama rekam/siaran), tidak dibangun ulang.
- Pemulihan draft: judul/pemateri/gain dipulihkan dari
  penyimpanan lokal (maksimal 24 jam) dan penanda bab didraftkan
  selama rekaman, melengkapi penanda sesi backend Phase 1.
- Auto-reconnect terkonfigurasi: per tujuan (bawaan protokol,
  mati, maks 3/5/10 berurutan, terus tanpa batas).
- LUFS check: perkiraan dari RMS bergerbang hening tanpa
  filter-K, diberi label bukan meter LUFS resmi.
- Ekspor/impor profil: tanpa kredensial sama sekali; impor
  ber-id baru, kolom rahasia diabaikan dan dilaporkan, operator
  mengisi ulang rahasia manual.
- Preset DSP Kajian: ditunda. Kompresor/limiter mengubah
  karakter suara rekaman utama dan belum teruji A/B dengan mic
  serta akustik pondok sungguhan.
