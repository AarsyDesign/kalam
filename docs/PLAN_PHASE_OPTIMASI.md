# Plan Phase Optimasi Kalam

Keputusan Arsyad, 20 Desember 2026: update dikerjakan tiap phase,
tidak langsung semuanya. Satu phase selesai, dibangun, diuji
operator, baru phase berikutnya dibuka. Rilis publik tiap phase
hanya atas kata Arsyad.

Prinsip semua phase: menyempurnakan MVP yang ada, bukan menambah
fitur besar. Rekaman lokal selalu jalan tanpa internet, tidak ada
telemetri, rahasia tetap di brankas sistem, bahasa Indonesia dan
Arab RTL penuh.

## Gerbang uji lapangan (berlaku sebelum klaim apa pun)

- Modal notif update dari v0.3.1 terpasang muncul untuk versi baru.
- Persen GPU Task Manager sesudah perbaikan tampilan, pembanding
  85% pada 17 Desember 2026.
- Pasang Model transkrip di Windows sesudah perbaikan checksum.
- Live ke server AzuraCast/Shoutcast sungguhan.
- Laptop pondok dengan mic wireless, sesi live panjang 2–3 jam.

## Phase 1 — v0.3.3 Keandalan sesi live (dikerjakan sekarang)

Tujuan: sesi kajian tidak hilang diam-diam.

1. Pencegah sleep Windows selama rekam atau siaran berjalan
   (`SetThreadExecutionState`, sistem tetap bangun; dilepas
   otomatis saat sesi selesai).
2. Konfirmasi sebelum menutup aplikasi saat rekam/siaran berjalan;
   menutup tidak lagi memutus sesi tanpa bertanya. Bila operator
   memilih tetap tutup, rekaman difinalisasi dan siaran dihentikan
   rapi.
3. Pemulihan crash: penanda bab, judul, dan pemateri tersimpan ke
   penanda sesi pendamping selama rekaman berjalan (bukan hanya
   saat berhenti), melengkapi header WAV berkala, M4A
   terfragmentasi, dan penanda sesi atomik yang sudah ada.
4. Peringatan disk menetap di layar: ruang bebas dan perkiraan
   sisa menit rekaman untuk format terpilih, melengkapi
   pemeriksaan disk sebelum/selama rekaman yang sudah ada.
5. Deteksi mic putus/stall: galat stream yang sudah ada dilengkapi
   deteksi tidak ada potongan audio masuk beberapa detik, dengan
   peringatan jelas dan penghentian rekaman jujur bila stall
   berlanjut, agar rekaman tidak terlihat jalan padahal kosong.
6. Indikator clipping menetap: badge CLIP bertahan sesudah puncak,
   hitungan clipping sesi, dan petunjuk menurunkan gain/mic,
   melengkapi meter peak yang sudah ada.

Selesai bila: build Windows jadi, test crate hijau, changelog dan
keterangan update ringkas tertulis, berkas build terkirim ke chat.
Belum rilis publik tanpa kata Arsyad.

## Phase 2 — v0.3.4 Kemudahan operator (menunggu phase 1 teruji)

1. Checklist kesiapan satu layar: mic, FFmpeg, tujuan, disk,
   internet; semua hijau sebelum live.
2. Uji koneksi tujuan tanpa benar-benar live.
3. Modal update lebih detail: versi sekarang ke terbaru, catatan,
   ukuran unduhan, riwayat.
4. Panduan operator satu halaman: urutan live, urutan berhenti,
   troubleshooting umum.

## Phase 3 — Poles dan keputusan (menunggu phase 2)

1. Code signing / SmartScreen: SignPath Foundation, Microsoft
   Store MSIX, sertifikat berbayar, atau tetap tanpa tanda tangan.
   Keputusan Arsyad.
2. Ukuran installer dan aset rilis, checksum tiap aset, zip
   portabel selalu lengkap.
3. Transkrip: kecepatan, batal di tengah, hapus model, peringatan
   potongan Arab tertulis Latin wajib diperiksa.

## Diparkir (tidak masuk phase mana pun tanpa keputusan baru)

- Panel stasiun multi-penyedia.
- Transkrip live.
- Catch-up feedback.
- Linux (terakhiran).
- Integrasi PushNotif ke HP operator (baru dibahas).
