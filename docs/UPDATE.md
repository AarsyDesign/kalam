# Pemeriksa update Kalam

Tombol **Pengaturan → Update Aplikasi → Periksa Update** membaca
manifest rilis `latest.json` dari GitHub Releases repo
`AarsyDesign/kalam`, membandingkan versi, dan memberi tahu
bila ada versi baru. **Tidak ada yang diunduh atau dipasang
tanpa klik operator.** Bila versi baru ada, tombol unduh muncul
dan membuka alamat paket di manifest.

## Isi manifest latest.json

Manifest yang dibaca pemeriksa update berbentuk:

```json
{
  "version": "0.3.4",
  "notes": "Keterangan ringkas panel update.",
  "pub_date": "2026-12-22T00:00:00Z",
  "history": [
    { "version": "0.3.3", "notes": "Catatan ringkas versi sebelumnya." }
  ],
  "platforms": {
    "windows-x86_64": {
      "url": "https://github.com/AarsyDesign/kalam/releases/download/v0.3.4/Kalam_0.3.4_x64-setup.exe",
      "size_bytes": 40123456
    }
  }
}
```

`pub_date`, `history`, dan `size_bytes` opsional (manifest lama
tanpa kolom itu tetap sah). Modal update detail menampilkan
versi sekarang ke terbaru, catatan, tanggal, ukuran unduhan
bila tercantum (bila tidak, dikatakan tidak tercantum),
riwayat versi sebelumnya, dan riwayat versi yang pernah
ditunda operator (tersimpan lokal). Tidak ada yang diunduh
atau dipasang diam-diam.

## Repo publik dan installer

Repo Kalam sudah publik sejak 15 Desember 2026, jadi manifest
dan aset rilis bisa dibaca aplikasi tanpa token. Token tetap
**tidak boleh ditanam di aplikasi**.

Sejak v0.2.2 rilis menyediakan installer NSIS
(`Kalam_x.y.z_x64-setup.exe`, terpasang per pengguna tanpa hak
admin) di samping exe portabel `kalam.exe`. Alamat paket di
`latest.json` menunjuk ke installer, sehingga tombol unduh
update memasang versi baru di atas instalasi lama.

## Aktivasi paket bertanda tangan

Pemeriksa di atas adalah tahap pemberitahuan + unduh manual.
Pasang-otomatis yang aman memakai Tauri updater dengan paket
NSIS bertanda tangan kunci aplikasi. Langkah aktivasi saat
rilis dibuka publik:

1. Buat pasangan kunci penandatangan sekali saja dengan Tauri
   CLI (`tauri signer generate`). Kunci privat disimpan di
   brankas aman pemilik dan sebagai GitHub Actions secret
   `TAURI_SIGNING_PRIVATE_KEY` (+ kata sandinya bila ada);
   **jangan** commit, jangan kirim lewat chat, jangan tampilkan
   di laporan. Kunci publik masuk `tauri.conf.json` bagian
   plugin updater.
2. Tambahkan `tauri-plugin-updater`, capability
   `updater:default`, endpoint
   `https://github.com/AarsyDesign/kalam/releases/latest/download/latest.json`,
   dan `bundle.createUpdaterArtifacts: true`.
3. Rilis dibangun sebagai installer NSIS (bukan exe portabel)
   di GitHub Actions dengan secret di atas; hasil `.exe` +
   `.sig` dan `latest.json` diunggah sebagai aset rilis.
4. Aplikasi memverifikasi tanda tangan paket dengan kunci
   publik sebelum memasang; unduh dan pasang tetap hanya atas
   klik operator.

Catatan: langkah 3 di atas sudah terpenuhi sejak v0.2.2
(installer NSIS dibangun GitHub Actions); yang tersisa adalah
kunci penandatangan dan plugin updater.

Kehilangan kunci privat berarti instalasi lama tidak bisa lagi
menerima update bertanda tangan dari kunci itu, jadi cadangkan
di brankas aman sejak dibuat. Belum ada kunci yang dibuat pada
v0.2.0; pembuatan kunci adalah langkah aktivasi di atas.
