# Phase 3 — Kalam v0.3.5 Poles (dirilis 24 Des 2026)

Keputusan Arsyad 24 Des 2026: fitur berikutnya dikerjakan dulu,
uji lapangan menyusul di v0.3.5. Rilis publik atas kata Arsyad 24 Des 2026.

## Dikerjakan

1. Transkrip: kemajuan menampilkan waktu berjalan dan perkiraan
   sisa detik dari persen nyata mesin transkrip (bukan angka
   karangan). Batal di tengah dan Hapus Model sudah ada sejak
   v0.3.0 dan tetap berlaku.
2. Transkrip: peringatan menetap di panel bahwa potongan Arab
   mungkin tertulis Latin atau keliru; ayat, hadis, dan istilah
   Arab wajib diperiksa sebelum catatan dibagikan. Bahasa
   Indonesia dan Arab.
3. Rilis: skrip `scripts/buat-checksum-rilis.py` membuat
   `SHA256SUMS.txt` untuk semua aset di folder rilis, supaya
   unduhan bisa diverifikasi. Zip portabel tetap lengkap
   (exe + FFmpeg + lisensi) seperti rilis sebelumnya.
4. Versi dinaikkan ke 0.3.5 (Cargo.toml + tauri.conf.json),
   changelog dan keterangan ringkas panel update disiapkan.

## Menunggu keputusan Arsyad

- Code signing / SmartScreen: SignPath Foundation, Microsoft
  Store MSIX, sertifikat berbayar, atau tetap tanpa tanda
  tangan. Tidak dikerjakan tanpa pilihan Arsyad.

## Gerbang uji lapangan v0.3.5 (sebelum klaim apa pun)

- Laptop pondok + mic wireless, sesi live panjang 2–3 jam.
- Live ke server AzuraCast/Shoutcast sungguhan.
- Modal notif update dari versi terpasang sebelumnya.
- Pasang Model transkrip di Windows + transkrip rekaman kajian
  sungguhan, periksa potongan Arabnya.
- Persen GPU Task Manager selama meter berjalan.

Keterangan ringkas panel update v0.3.5:
"Transkrip kini menampilkan perkiraan sisa waktu dan peringatan
memeriksa potongan Arab sebelum catatan dibagikan. Aset rilis
dilengkapi checksum SHA-256."
