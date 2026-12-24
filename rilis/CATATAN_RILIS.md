## [0.3.5] - 2026-12-24

Kalam v0.3.5 (phase 3 optimasi): poles transkrip dan rilis.
Uji lapangan pondok menyusul pada versi ini sebelum klaim
apa pun.

### Ditambahkan

- Kemajuan transkrip menampilkan waktu berjalan dan perkiraan
  sisa detik dari persen nyata mesin transkrip, melengkapi
  tombol Batalkan dan Hapus Model yang sudah ada.
- Peringatan menetap di panel Transkrip: potongan Arab dalam
  kajian mungkin tertulis Latin atau keliru, ayat, hadis, dan
  istilah Arab wajib diperiksa sebelum catatan dibagikan.
  Bahasa Indonesia dan Arab.
- Skrip pembuat `SHA256SUMS.txt` untuk aset rilis
  (`scripts/buat-checksum-rilis.py`), supaya unduhan installer
  dan zip portabel bisa diverifikasi checksum-nya.

### Catatan

- Code signing / SmartScreen menunggu keputusan Arsyad
  (SignPath Foundation, Microsoft Store MSIX, sertifikat
  berbayar, atau tetap tanpa tanda tangan).
