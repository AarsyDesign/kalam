# Changelog

Semua perubahan penting Kalam dicatat di berkas ini.

Formatnya mengikuti [Keep a Changelog](https://keepachangelog.com/id/1.1.0/),
dan penomoran versi mengikuti
[Semantic Versioning](https://semver.org/lang/id/).

Setiap perubahan yang terasa oleh pengguna wajib dicatat di bagian
**Belum Dirilis** pada commit atau pull request yang sama. Saat versi
baru diterbitkan, isi bagian itu dipindah ke judul versi beserta
tanggalnya, dan catatan rilis GitHub diambil dari bagian tersebut.

## [Belum Dirilis]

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

## [0.3.4] - 2026-12-22

Kalam v0.3.4 (phase 2 optimasi): kemudahan operator.
Checklist kesiapan satu layar, uji koneksi tujuan tanpa live,
modal update lebih detail, dan panduan operator satu halaman.

### Ditambahkan

- Checklist kesiapan satu layar di halaman Live & Rekam:
  mikrofon, FFmpeg, tujuan siaran, disk, dan internet, semua
  dari pemeriksaan nyata (keadaan mesin mic, FFmpeg
  tervalidasi, tujuan ikut disiarkan beserta rahasia
  tersimpan, ruang disk folder rekaman, dan jangkauan TCP
  server tujuan). Baris gagal menampilkan sebab dan langkah
  perbaikan dalam bahasa Indonesia dan Arab. Baris kuning
  berarti rekaman lokal siap tetapi siaran mungkin belum.
- Uji Koneksi pada kartu tujuan di Pengaturan: memeriksa
  jangkauan server (TCP, halaman status Icecast/Shoutcast
  tanpa kredensial, jabat tangan RTMP tanpa publish) tanpa
  membuka stream publik dan tanpa merekam. Hasil jujur:
  berhasil (tujuan sedang live), gagal, atau tidak bisa
  dipastikan — kata sandi source dan Stream Key tidak dikirim
  untuk uji ini, jadi hanya terbukti saat siaran berhasil
  terhubung. Nilai rahasia tidak pernah dibaca untuk uji.
- Modal update lebih detail: versi sekarang ke versi
  terbaru, catatan ringkas, tanggal rilis, ukuran unduhan
  bila manifest mencantumkannya (bila tidak, dikatakan tidak
  tercantum), riwayat versi sebelumnya dari manifest, dan
  riwayat versi yang pernah ditunda operator. Tidak ada yang
  diunduh atau dipasang diam-diam; unduhan tetap dibuka di
  browser atas klik operator.
- Panduan operator satu halaman: urutan live, urutan
  berhenti, troubleshooting umum (mic tidak terbaca, FFmpeg
  belum ada, disk penuh, koneksi putus, clipping, tujuan
  ditolak, update), dan catatan keamanan. Bahasa Indonesia
  dan Arab RTL.
- Sambung ulang otomatis terkonfigurasi per tujuan: bawaan
  protokol, mati, maksimal 3/5/10 kali berurutan, atau terus
  tanpa batas. Hitungan berurutan sejak live stabil terakhir;
  rekaman lokal tidak pernah ikut berhenti.
- Perkiraan loudness sesi di halaman Live: pendekatan LUFS
  dari RMS bergerbang hening (tanpa filter-K, bukan meter
  LUFS resmi) dengan petunjuk level bicara, untuk memeriksa
  gain sebelum dan selama kajian.
- Pemulihan draft: judul, pemateri, dan gain tersimpan lokal
  dan dipulihkan saat Kalam dibuka lagi (maksimal 24 jam);
  penanda bab selama rekaman juga didraftkan sebagai cadangan
  penanda sesi. Tidak ada yang dikirim ke mana pun.
- Ekspor/impor profil operator: tujuan siaran dan format
  rekaman bisa dipindah ke laptop lain sebagai JSON.
  Ekspor tidak pernah membawa kata sandi atau Stream Key;
  impor memberi id baru tanpa rahasia, mengabaikan dan
  melaporkan kolom rahasia apa pun di berkas, dan melewati
  tujuan yang sama persis. Operator wajib mengisi ulang
  rahasia tiap tujuan sesudah impor, dengan peringatan bahwa
  berkas profil berisi alamat server tujuan.

### Catatan

- Pencegah sleep (wake-lock) sudah ada sejak phase 1
  v0.3.3 dan tetap berlaku selama rekaman atau siaran.
- Preset DSP "Kajian" (kompresor/limiter otomatis) ditunda:
  mengubah karakter suara tanpa uji A/B lapangan dengan mic
  dan akustik pondok sungguhan berisiko menurunkan kualitas
  rekaman utama. Perkiraan loudness dan indikator clipping
  membantu operator mengatur gain manual lebih dulu.
- ShawtLive hanya contoh referensi ide; tidak diintegrasikan
  dan tidak ada kode GPL yang disalin. Kalam tetap MIT tanpa
  telemetri, dan rahasia tetap di brankas sistem.

## [0.3.3] - 2026-12-22

Kalam v0.3.3 (phase 1 optimasi): keandalan
sesi live. Laptop tidak tidur di tengah kajian, menutup aplikasi
saat sesi berjalan meminta konfirmasi, penanda bab tersimpan
selama rekaman, dan peringatan disk, mikrofon, serta clipping
menetap di layar. Rencana phase lengkap di
`docs/PLAN_PHASE_OPTIMASI.md`.

### Ditambahkan

- Pencegah sleep Windows selama rekaman atau siaran berjalan:
  sistem tetap bangun sampai sesi selesai, lalu dilepas otomatis.
- Konfirmasi sebelum menutup aplikasi saat rekaman atau siaran
  berjalan. Menutup tidak lagi memutus sesi tanpa bertanya; bila
  operator memilih tetap tutup, siaran dihentikan dan rekaman
  difinalisasi rapi. Bahasa Indonesia dan Arab.
- Penanda bab, judul, dan pemateri tersimpan ke penanda sesi
  pendamping selama rekaman berjalan, bukan hanya saat berhenti,
  melengkapi header WAV berkala, M4A terfragmentasi, dan penanda
  sesi atomik yang sudah ada. Crash di tengah kajian tidak lagi
  menghilangkan penanda.
- Baris keselamatan sesi di halaman Live: ruang disk bebas dan
  perkiraan sisa menit/jam rekaman untuk format terpilih,
  menetap di layar selama rekaman, melengkapi pemeriksaan disk
  sebelum dan selama rekaman yang sudah ada.
- Deteksi mikrofon stall: bila tidak ada audio masuk beberapa
  detik (mic dicabut, berganti perangkat, driver diam) tanpa
  galat stream, operator diperingatkan jelas; rekaman yang stall
  lebih dari 8 detik dihentikan jujur agar tidak terlihat jalan
  padahal kosong. Melengkapi deteksi galat stream yang sudah ada.
- Indikator clipping menetap: badge CLIP bertahan sesudah puncak,
  hitungan clipping sesi tampil di meter dan baris keselamatan,
  dengan petunjuk menurunkan gain atau menjauhkan mic.

### Diperbaiki

- Poster bawaan RTMP mengikuti gambar latar WebP v0.3.2; rujukan
  berkas `.jpg` lama yang sudah tidak ada membuat crate gagal
  dibangun dari salinan lokal bersih.

## [0.3.2] - 2026-12-20

Kalam v0.3.2 (update patch): pemberitahuan update otomatis saat aplikasi dibuka, dan tampilan jauh lebih ringan di GPU terintegrasi. Update bisa dipasang dari pemberitahuan atau pemeriksa update di dalam aplikasi.

### Ditambahkan

- Pemberitahuan update otomatis saat aplikasi dibuka: Kalam
  memeriksa versi baru sekali di latar belakang (ditunda
  sesaat agar jendela tampil dulu) dan, bila ada, menampilkan
  modal berisi versi baru beserta keterangan ringkasnya,
  dengan tombol **Unduh Versi Baru** dan **Nanti**. Versi
  yang ditunda tidak dimunculkan lagi; versi lebih baru
  berikutnya tetap muncul. Gagal atau offline diam saja,
  tidak ada yang diunduh atau dipasang diam-diam, dan tidak
  ada telemetri — satu-satunya jaringan adalah membaca
  `latest.json` GitHub Releases, sama seperti tombol
  Periksa Update manual di Pengaturan yang tetap bekerja.
  Bahasa Indonesia dan Arab.

### Diperbaiki

- Tampilan jauh lebih ringan lagi di GPU terintegrasi. Panel kaca
  tidak lagi memakai blur latar (`backdrop-filter`) yang menutupi
  sekitar 83% luas jendela dan dihitung ulang WebView2 tiap meter
  bergerak; kesan kaca dipertahankan lewat gradien tembus pandang
  yang sedikit lebih pekat, tepi terang, bayangan, dan kilau mouse.
  Latar foto tidak lagi parallax mengikuti mouse, lapisan kabut
  seukuran layar, titik status terhubung tidak berdenyut terus,
  dan meter menggambar bar dengan `scaleY` serta hanya menyentuh
  segmen yang berubah, bukan layout ulang 15 kali per detik.
- Gambar latar pemandangan per halaman dikompresi dari JPEG ke
  WebP kualitas tinggi pada resolusi HD yang sama (1920 piksel),
  total 2,87 MB menjadi 1,81 MB. Arah desain dan atribusi
  Unsplash tidak berubah; di balik panel kaca perbedaan visual
  tidak berarti. Berkas installer dan zip portabel pada rilis
  v0.3.1 diperbarui dengan hasil kompresi ini tanpa menaikkan
  versi.

## [0.3.1] - 2026-12-16

Update patch ini memperbaiki jalur gagal siaran dan rekaman,
memperbaiki **Pasang Model** transkrip, meringankan tampilan di
GPU terintegrasi, mencatat hasil uji RTMP Telegram beberapa
channel oleh operator, dan menambah penghitung data terkirim
selama sesi live. Update bisa dipasang dari pemeriksa update
di dalam aplikasi sesudah rilis ini terbit.

### Ditambahkan

- Penghitung data keluar sesi siaran: kartu tujuan di halaman
  Live dan Pengaturan menampilkan total data yang benar-benar
  terkirim ke server pada sesi itu (KB/MB) beserta laju kirim
  saat ini (kbps, atau Mbps bila besar), dan halaman Live
  menampilkan total semua tujuan. Angka dihitung dari byte
  asli yang terkirim (byte MP3 sesudah tertulis ke socket
  Icecast/Shoutcast, `total_size` kemajuan FFmpeg untuk RTMP),
  bukan perkiraan bitrate dikali waktu; laju diambil dari
  jendela sampel byte beberapa detik terakhir dan turun ke
  nol bila aliran berhenti. Total direset saat tujuan dimulai
  lagi dan tetap terbaca sesudah berhenti sampai sesi
  berikutnya, jadi pemakaian kuota dua channel RTMP terlihat
  apa adanya. Bahasa Indonesia dan Arab.

- RTMP Telegram beberapa channel teruji operator: membuka
  channel lain mengeluarkan akun dari tampilan live pertama,
  tetapi live channel tetap berjalan selama sesi RTMP menyala
  dan Kalam terkoneksi sebagai pendengar; keluar dari panggilan
  RTMP di akun utama tidak menutup live channel itu sendiri.

### Diperbaiki

- Tampilan jauh lebih ringan di GPU terintegrasi: latar foto
  per halaman kini statis (animasi zoom dan kabut beranimasi
  yang memaksa panel kaca dihitung ulang tiap frame dihapus),
  lapisan latar halaman lain disembunyikan, blur kaca
  diperkecil, parallax mouse hanya menggerakkan latar aktif,
  meter demo lama tidak lagi berputar di aplikasi nyata, meter
  asli tidak mengecat saat halaman Live atau jendela tidak
  terlihat, dan semua animasi berhenti saat jendela tidak
  aktif. Tampilan kaca dan arah desain tidak berubah.

- **Pasang Model** transkrip tidak lagi gagal dengan pesan
  checksum resmi tidak ditemukan: checksum model kini dibaca
  dari field yang benar pada API Hugging Face (`lfs.sha256`).
  Bila API sumber resmi tidak bisa dihubungi (mis. rate-limit
  IP bersama), pemasangan memakai checksum resmi yang terpin
  di aplikasi dan unduhan tetap diverifikasi penuh terhadap
  checksum itu. Verifikasi sertifikat sumber unduhan memakai
  trust store sistem operasi, jadi jaringan dengan proxy TLS
  resmi tetap bisa memasang model.
- Istilah panel Transkrip dibetulkan: yang dipasang adalah
  **model transkripsi**, bukan transkrip. Tombol kini
  **Pasang Model** (sebelumnya "Unduh Transkrip"), status
  "Model belum terpasang" / "Model siap", dan seluruh pesan
  pemasangan, kegagalan, serta penghapusan model mengikuti
  istilah yang sama, termasuk versi bahasa Arabnya.
- Tujuan siaran yang gagal fatal (kata sandi ditolak, poster
  hilang, FFmpeg gagal, RTMP habis percobaan ulang) kini bisa
  dimulai lagi tanpa restart aplikasi; status dan pemberitahuan
  mengikuti keadaan backend yang sebenarnya, tidak lagi
  mengklaim menyambung padahal berhenti. Tombol mulai tujuan
  aktif tidak lagi sukses palsu, dan tujuan SRT tidak terhitung
  ikut disiarkan.
- Status live hanya tampil setelah aliran audio terbukti
  terkirim ke server. Bila mikrofon dicabut, mesin audio mati,
  atau encoder diam, cabang turun ke menyambung ulang dengan
  pesan jujur, tidak tetap live tanpa audio.
- Rekaman yang gagal di tengah jalan (encoder mati, disk
  penuh, mikrofon terputus) berhenti dengan pesan jujur dan
  membuka kunci tampilan sehingga bisa mulai lagi tanpa
  restart. Ruang disk diperiksa sebelum dan selama rekaman;
  rekaman ditolak atau dihentikan jujur sebelum disk benar-benar
  habis. Header WAV dan penanda sesi tersimpan berkala dan
  atomik, jadi rekaman sebagian tetap terbaca bila aplikasi
  tertutup mendadak, dan penanda yang korup dicadangkan, tidak
  hilang diam-diam.
- Pembaruan judul kajian dan pemateri di tengah siaran kini
  benar-benar terkirim sebagai metadata Shoutcast; mengetik
  pemateri tidak lagi menimbulkan galat.
- Daftar arsip membaca header berkas saja untuk durasi, tidak
  lagi memuat seluruh rekaman besar ke memori, dan berkas korup
  tidak menggantungkan daftar.
- FFmpeg yang rusak atau tanpa encoder yang dibutuhkan tidak
  lagi dinyatakan siap dan tidak menutupi FFmpeg sehat lain.
  Klasifikasi gagal diperbaiki: Icecast 403 (mount mungkin
  dipakai AutoDJ) dicoba ulang dengan pesan yang menyebut
  kemungkinan itu, respons kosong Shoutcast dibatasi
  percobaannya, dan penghitung percobaan RTMP disetel ulang
  sesudah live terbukti lama.
- Menghentikan tujuan yang sedang menyambung tidak lagi
  membekukan tampilan. Uninstall dengan pilihan hapus data kini
  menghapus folder data Kalam yang benar beserta kredensialnya,
  tanpa menyentuh folder rekaman.

## [0.3.0] - 2026-12-16

### Ditambahkan

- Panel **Transkrip Catatan Kajian** baru di dock: rekaman
  M4A, MP3, FLAC, atau WAV diubah jadi catatan teks bahasa
  Indonesia yang bisa diedit, babnya mengikuti penanda sesi,
  tersimpan di samping rekaman sebagai `<nama>-catatan.md`,
  dan bisa diekspor sebagai dokumen teks. Transkrip berjalan
  lokal dengan whisper.cpp dan model whisper-small-id;
  model (±264 MB) dan mesin (±9 MB) **tidak ikut installer**
  dan hanya diunduh atas klik serta persetujuan operator saat
  pertama ingin memakai, dengan kemajuan, tombol batal, dan
  verifikasi checksum SHA-256 terhadap sumber resminya.
  Tanpa unduhan aplikasi tetap ringan, unduhan bisa dihapus
  lagi, dan proses transkrip berjalan di latar bisa
  dibatalkan tanpa mengganggu rekaman dan siaran. Penanda
  sesi sekarang tersimpan permanen bersama rekaman.
- Pilihan **format rekaman lokal** di Pengaturan: **M4A (AAC
  128 kbps, bawaan, ±58 MB/jam)** yang ramping, jernih untuk
  kajian, dan langsung cocok dibagikan termasuk ke Telegram;
  **MP3 128 kbps (±58 MB/jam)**; **FLAC tanpa hilang kualitas
  (±310 MB/jam)** untuk arsip; dan **WAV penuh (±690 MB/jam)**
  yang jalan tanpa FFmpeg. Perkiraan ukuran per jam tampil di
  pilihan. Format terkompresi ditulis FFmpeg pendamping sebagai
  cabang independen yang tidak bergantung internet, M4A
  terfragmentasi agar tetap bisa diputar walau aplikasi tertutup
  mendadak, judul/pemateri/tanggal tertulis sebagai metadata,
  dan tanpa FFmpeg format selain WAV menolak mulai dengan pesan
  jujur. Arsip, pemutar, dan editor mengenali M4A, MP3, FLAC,
  dan WAV: filter per format, durasi terbaca dari header berkas,
  waveform asli dan potong/fade/normalisasi untuk semua format.
- Mesin siaran **Shoutcast DNAS 1 dan 2** yang berfungsi: host,
  port pendengar (Kalam menyambung sumber ke port di atasnya secara
  otomatis), Stream ID, login DJ opsional atau kata sandi sumber
  saja, bitrate MP3 mulai 32 kbps, cabang independen seperti
  Icecast dan RTMP sehingga rekaman lokal tidak berhenti bila
  Shoutcast putus. Judul kajian beserta pemateri terkirim sebagai
  metadata judul yang sedang diputar, diperbarui saat judul diubah
  di aplikasi, dan disegarkan berkala. Kata sandi yang ditolak
  berhenti dengan pesan perbaikan; bila stream masih dipakai
  putaran harian (Liquidsoap/AutoDJ), Kalam menunggu dengan status
  jelas dan menyambung ulang sendiri begitu stream bebas, tanpa
  menendang sumber lain. Formulir Shoutcast menjelaskan kolom
  sesuai DNAS dan cara mengambil alih dari putaran harian, dalam
  bahasa Indonesia dan Arab.
- FFmpeg essentials resmi Gyan sekarang **dibundel bersama Kalam**
  (versi dipin, checksum SHA-256 diverifikasi saat build), jadi
  sekali pasang siaran dan ekspor MP3 langsung jalan tanpa memasang
  apa pun lagi. Installer punya halaman pilihan komponen: Kalam
  wajib, FFmpeg pendamping tercentang bawaan dan bisa dimatikan
  operator yang sudah punya FFmpeg sendiri; pilihan tersimpan dan
  dihormati update berikutnya. Exe portabel didampingi `ffmpeg.exe`
  dan `LICENSE-FFmpeg.txt` (GPLv3) dalam zip yang sama. Panel FFmpeg
  menampilkan keterangan **bawaan**, dan tombol pasang winget tetap
  jadi cadangan bila bawaan dimatikan atau hilang.
- Editor rekaman yang berfungsi: waveform asli dari berkas WAV, klik
  untuk memindah posisi putar, seret untuk memilih potongan, putar
  pilihan, fade masuk/keluar, normalisasi volume ke puncak −1 dBFS,
  penanda bab yang tersimpan bersama rekaman, simpan WAV potongan
  sebagai berkas baru, dan ekspor MP3 bertag judul, pemateri, dan
  tanggal memakai FFmpeg pendamping. Berkas WAV asli tidak pernah
  ditimpa.
- Folder rekaman bisa dipilih sendiri lewat Pengaturan, dengan tombol
  kembali ke folder bawaan `Documents/Kalam/rekaman`. Rekaman lama
  tidak dipindah otomatis, dan folder yang hilang atau tidak bisa
  ditulis ditolak dengan pesan jujur.
- Tombol **Pasang FFmpeg** satu klik di Pengaturan: memasang paket
  resmi Gyan.FFmpeg lewat winget Windows setelah persetujuan operator,
  kemajuan dan log tampil di panel Kalam saja tanpa jendela konsol,
  lalu keberadaan FFmpeg diperiksa ulang tanpa membuka ulang aplikasi.
- Pratinjau gambar poster channel RTMP setelah berkas dipilih, lengkap
  dengan tombol ganti dan hapus poster. Poster tersimpan dari sesi
  sebelumnya tampil lagi, berkas yang hilang ditandai jujur.
- Panel **Tentang** di Pengaturan: logo, tagline resmi **Rekaman aman,
  siaran tenang**, Written in Rust, versi, pengembang Aarsy Digital
  Media, tautan repo dan rilis, serta lisensi ringkas.
- Paket kontribusi terbuka: `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`,
  templat issue dan pull request, dan bagian Kontribusi di README.
- Changelog ini, dengan aturan pencatatan wajib di `CONTRIBUTING.md`.

### Diubah

- Panel FFmpeg di Pengaturan diperkecil jadi baris status ringkas:
  siap bawaan Kalam atau punya sendiri dengan versi kecil; bila
  belum ada, peringatan ringkas dengan tombol pasang satu klik dan
  cara manual singkat. Log pemasangan hanya tampil saat memasang.
- Bitrate audio tujuan siaran sekarang mulai 32 kbps (pilihan 32, 48,
  64, 96, 128, 160, 192 kbps), cocok untuk suara kajian dan koneksi
  sempit.
- Kartu tujuan siaran di halaman Live sekarang terpisah jelas per
  tujuan: nama besar, chip protokol, status terbaca, saklar berlabel.
  Tujuan banyak digulir tipis di area tujuan saja, penanda sesi
  terpisah dari kartu tujuan.
- Kartu tujuan di Pengaturan sekarang punya saklar **Ikut disiarkan**
  sendiri, dan saklar di kartu itu satu-satunya pengaturnya:
  pilihan Ikut disiarkan di formulir tambah/ubah tujuan dibuang.
  Tujuan baru bawaan ikut disiarkan, mengubah tujuan lewat formulir
  tidak mengubah keadaan saklar, dan keadaannya tersimpan serta
  konsisten dengan kartu Live. Mematikan tujuan yang sedang siaran
  ikut menghentikannya.
- Panel formulir Tujuan Baru tersembunyi secara bawaan, hanya muncul
  setelah tombol Tambah Tujuan atau Ubah ditekan.
- Pilihan bahasa antarmuka hanya ada di Pengaturan; tombol bahasa di
  dock dihapus.
- Scrollbar kustom tipis menyatu tema kaca gelap, panel Live utama
  tanpa scrollbar, tombol dan formulir diberi jarak napas yang rapi
  dan classy, kontrol tidak lagi putih.
- Panel **Tentang** dipindah ke kolom kanan halaman Pengaturan, di
  bawah panel Keamanan, supaya kolom pengaturan lebih seimbang.
  Atribusi di bawahnya dibuat singkat, dan ditambah ajakan hangat
  untuk ikut berkontribusi dengan tombol ke panduan kontribusi.
- Copywriting semua panel dirapikan: kalimat ringkas tanpa jargon,
  panel Update Aplikasi satu kalimat jelas, catatan rilis tidak
  mengulang nomor versi.
- Nama repo GitHub diganti dari `AarsyDesign/SiarKajian` menjadi
  `AarsyDesign/kalam`; tautan di aplikasi, README, dan pemeriksa
  update disesuaikan. Alamat lama dialihkan otomatis oleh GitHub.

### Diperbaiki

- Strip **Penanda Sesi** di halaman Live: tulisan keadaan kosong dan
  chip penanda kini sejajar di tengah strip secara vertikal, tidak
  lagi turun ke bawah labelnya, di kedua bahasa.
- Jendela konsol hitam tidak lagi muncul saat memasang FFmpeg,
  menyiarkan, atau mengekspor MP3; semua proses berjalan tanpa
  jendela dan lognya tampil di panel Kalam.
- Kotak log kosong di panel FFmpeg tidak lagi tampil sebelum
  pemasangan berjalan, dan perintah manual disembunyikan bila FFmpeg
  sudah ditemukan.
- Panel Perangkat rapi: nama mikrofon muat utuh, folder rekaman tidak
  patah kata.
- Halaman Terjadwal dan arsip rekaman tidak lagi menyisakan ruang
  kosong berlebihan, keadaan kosong arsip rapi di tengah panel, dan
  bar bawah timer tidak terpotong.

### Dihapus

- Kolom Alamat manifest update dan tombol simpannya di panel Update
  Aplikasi; pemeriksa update selalu membaca rilis publik GitHub Kalam.

## [0.2.2] - 2026-12-15

### Ditambahkan

- Installer Windows NSIS: terpasang per pengguna tanpa hak admin,
  bahasa installer Indonesia/English, folder Start Menu Kalam, bisa
  dihapus lewat Settings → Apps, WebView2 diunduh otomatis bila belum
  ada. Exe portabel tetap disediakan.
- README profesional dengan lencana Written in Rust, tabel unduh
  installer lawan portabel, langkah pasang, tabel fitur berstatus
  jujur, dan tangkapan layar.
- Berkas `LICENSE` MIT.

### Diubah

- Manifest update menunjuk ke installer, jadi tombol Unduh Versi Baru
  di aplikasi mengunduh installer.

## [0.2.1] - 2026-12-15

### Diperbaiki

- Indikator rekaman lokal tidak lagi berbentuk saklar yang tidak bisa
  dimatikan; diganti lencana terkunci bertuliskan Selalu jalan.
- Panel Editor dan Rekaman tidak lagi tenggelam atau terpotong di
  bawah; panel bisa digulir dan seluruh isi terlihat.
- Halaman Jadwal proporsinya seimbang, panel samping tidak kebesaran.
- Indikator status cabang di dock berlabel STATUS dengan titik Lokal,
  Icecast, dan RTMP, tepat di tengah dock.
- Halaman Pengaturan dirapikan dua kolom seimbang.

## [0.2.0] - 2026-12-15

Rilis publik pertama Kalam. **Rekaman aman, siaran tenang.**

### Ditambahkan

- Rekaman lokal WAV: pilihan perangkat input termasuk mic bawaan
  laptop dan receiver wireless yang terbaca Windows, level meter
  langsung, penanda bab saat merekam. Rekaman lokal selalu jalan dan
  tidak bergantung pada jaringan.
- Pemutaran rekaman di aplikasi: putar, jeda, lompat posisi, dari
  daftar arsip maupun bar pemutar bawah.
- Tujuan siaran generik bernama bebas mengikuti server yang dicolok:
  Icecast (misalnya AzuraCast) dengan reconnect otomatis bertahap,
  dan RTMP multi-stream (misalnya Telegram) banyak tujuan sekaligus
  dari suara yang sama, poster JPG/PNG atau poster bawaan. Setiap
  tujuan cabang independen; satu tujuan mati tidak menjatuhkan
  rekaman maupun tujuan lain.
- Dua bahasa: Indonesia dan Arab RTL penuh, pilihan tersimpan.
- Logo كلام Hayyakum Allah Taweel Bold putih lembut, font Arab Readex
  Pro, teks Indonesia Plus Jakarta Sans.
- Pemeriksa update dari GitHub Releases: memberi tahu versi baru dan
  menawarkan unduhan, tidak memasang apa pun tanpa klik operator.
- Rahasia kata sandi source dan Stream Key tersimpan di Windows
  Credential Manager, tidak pernah masuk repo atau berkas pengaturan.
- Struktur Shoutcast dan SRT siap dengan formulirnya, mesinnya belum
  aktif dan tombolnya menolak dengan jujur.
- Editor dan Terjadwal tampil sebagai pratinjau berlabel jelas belum
  berfungsi, tanpa data contoh palsu.

[Belum Dirilis]: https://github.com/AarsyDesign/kalam/compare/v0.3.2...HEAD
[0.3.2]: https://github.com/AarsyDesign/kalam/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/AarsyDesign/kalam/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/AarsyDesign/kalam/compare/v0.2.2...v0.3.0
[0.2.2]: https://github.com/AarsyDesign/kalam/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/AarsyDesign/kalam/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/AarsyDesign/kalam/releases/tag/v0.2.0
