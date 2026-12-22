//! app-core Kalam: mesin sesi operator kajian.
//!
//! Berfungsi nyata: daftar perangkat input, monitor level mic,
//! rekam lokal M4A/MP3/FLAC/WAV (cabang wajib, tidak bergantung
//! jaringan),
//! daftar rekaman, dan cabang siaran generik di modul broadcast
//! (tujuan Icecast dan RTMP bernama bebas dari operator, struktur
//! Shoutcast DNAS 1 dan 2, SRT disiapkan). Satu sumber mic bercabang ke rekaman
//! dan semua tujuan lewat hub audio; cabang yang putus tidak
//! menjatuhkan rekaman lokal.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use audio_core::{level_of, CaptureHandle};
use recorder::WavWriter16;
use serde::{Deserialize, Serialize};

use broadcast::hidden_command;

pub mod broadcast;
pub mod editor;
pub mod readiness;
pub mod transcript;
use broadcast::{AudioChunk, AudioHub};

pub use audio_core::{list_input_devices, InputDeviceInfo};

/// Format rekaman lokal pilihan operator. M4A (AAC 128 kbps)
/// adalah bawaan: ramping, jernih untuk kajian, dan langsung
/// cocok dibagikan, termasuk ke Telegram. MP3 sama rampingnya.
/// FLAC tanpa hilang kualitas. WAV penuh tanpa kompresi dan
/// satu-satunya yang jalan tanpa FFmpeg pendamping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum RecordingFormat {
    #[default]
    M4a,
    Mp3,
    Flac,
    Wav,
}

impl RecordingFormat {
    pub fn extension(&self) -> &'static str {
        match self {
            RecordingFormat::M4a => "m4a",
            RecordingFormat::Mp3 => "mp3",
            RecordingFormat::Flac => "flac",
            RecordingFormat::Wav => "wav",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            RecordingFormat::M4a => "M4A",
            RecordingFormat::Mp3 => "MP3",
            RecordingFormat::Flac => "FLAC",
            RecordingFormat::Wav => "WAV",
        }
    }

    /// Format terkompresi ditulis FFmpeg pendamping; WAV ditulis
    /// langsung oleh Kalam dan tidak membutuhkannya.
    pub fn needs_ffmpeg(&self) -> bool {
        !matches!(self, RecordingFormat::Wav)
    }

    /// Perkiraan ukuran satu jam rekaman dalam byte, jujur
    /// sebagai perkiraan: M4A/MP3 tetap 128 kbps, FLAC untuk
    /// suara kajian kira-kira 45% dari WAV, WAV persis dari
    /// format capture.
    pub fn approx_bytes_per_hour(&self, sample_rate: u32, channels: u16) -> u64 {
        match self {
            RecordingFormat::M4a | RecordingFormat::Mp3 => 128_000 / 8 * 3600,
            RecordingFormat::Flac => {
                (sample_rate as u64 * channels.max(1) as u64 * 2 * 3600 * 45) / 100
            }
            RecordingFormat::Wav => sample_rate as u64 * channels.max(1) as u64 * 2 * 3600,
        }
    }

    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "m4a" => Some(RecordingFormat::M4a),
            "mp3" => Some(RecordingFormat::Mp3),
            "flac" => Some(RecordingFormat::Flac),
            "wav" => Some(RecordingFormat::Wav),
            _ => None,
        }
    }
}

/// Ekstensi rekaman yang dikenali arsip, pemutar, dan editor.
pub const RECORDING_EXTENSIONS: [&str; 4] = ["m4a", "mp3", "flac", "wav"];

/// Peristiwa level untuk meter UI, dikirim berkala dari thread
/// mesin (sekitar 15 kali per detik, diagregasi dari potongan
/// capture yang tiba di antaranya).
#[derive(Debug, Clone, Copy, Serialize)]
pub struct LevelEvent {
    pub peak_dbfs: f32,
    pub rms_dbfs: f32,
    pub clipping: bool,
}

/// Akumulator loudness perkiraan: energi RMS potongan audio di
/// atas gerbang hening (-50 dBFS) dirata-rata, lalu dikurangi
/// offset BS.1770 0,691. Tanpa filter-K, jadi hasilnya
/// pendekatan untuk memeriksa level bicara operator (terlalu
/// pelan / pas / terlalu keras), bukan pengukuran LUFS resmi
/// untuk siaran. Hening antar kalimat tidak mengencerkan nilai.
#[derive(Debug, Clone, Default)]
pub struct LoudnessAccumulator {
    energy_sum: f64,
    gated_samples: u64,
}

impl LoudnessAccumulator {
    /// Gerbang hening: potongan dengan RMS di bawah ini dianggap
    /// jeda, tidak masuk hitungan.
    pub const GATE_RMS: f32 = 0.003_162_3; // -50 dBFS

    pub fn add_chunk(&mut self, rms: f32, sample_count: usize) {
        if rms >= Self::GATE_RMS && sample_count > 0 {
            self.energy_sum += (rms as f64).powi(2) * sample_count as f64;
            self.gated_samples += sample_count as u64;
        }
    }

    pub fn reset(&mut self) {
        self.energy_sum = 0.0;
        self.gated_samples = 0;
    }

    /// Perkiraan LUFS terintegrasi, None bila belum ada audio
    /// bergerbang.
    pub fn approx_lufs(&self) -> Option<f32> {
        if self.gated_samples == 0 {
            return None;
        }
        let mean_square = self.energy_sum / self.gated_samples as f64;
        if mean_square <= 0.0 {
            return None;
        }
        Some((10.0 * mean_square.log10() - 0.691) as f32)
    }

    pub fn gated_seconds(&self, sample_rate: u32, channels: u16) -> f64 {
        let per_second = (sample_rate.max(1) as u64) * (channels.max(1) as u64);
        self.gated_samples as f64 / per_second as f64
    }
}

/// Keadaan rekaman yang sedang berjalan.
#[derive(Debug, Clone, Serialize)]
pub struct RecordingStatus {
    pub path: String,
    pub file_name: String,
    pub title: String,
    pub speaker: String,
    pub started_unix: u64,
    pub elapsed_seconds: f64,
    pub size_bytes: u64,
    pub dropped_chunks: u64,
    /// Label format rekaman berjalan: M4A, MP3, FLAC, atau WAV.
    pub format: String,
    /// Ruang bebas disk folder rekaman saat terakhir diperiksa
    /// (sebelum mulai, lalu berkala). None bila tidak bisa
    /// diperiksa di platform ini.
    pub disk_free_bytes: Option<u64>,
    /// Peringatan ruang disk menipis untuk format ini, bila ada.
    pub disk_warning: Option<String>,
    /// Perkiraan sisa menit rekaman dari ruang bebas terakhir
    /// untuk format ini. None bila ruang bebas tidak diketahui.
    pub disk_estimated_minutes: Option<f64>,
    /// Peringatan lain yang tidak boleh ditelan selama rekaman
    /// berjalan (potongan audio hilang, penanda sesi gagal
    /// disimpan). UI wajib menampilkannya.
    pub warning: Option<String>,
}

/// Ringkasan setelah rekaman dihentikan dan berkas difinalisasi.
#[derive(Debug, Clone, Serialize)]
pub struct RecordingSummary {
    pub path: String,
    pub file_name: String,
    pub duration_seconds: f64,
    pub size_bytes: u64,
    pub dropped_chunks: u64,
    /// Peringatan nonfatal sesudah berhenti (mis. penanda sesi
    /// gagal diperbarui padahal audionya tersimpan).
    pub warning: Option<String>,
}

/// Keadaan mesin untuk ditampilkan UI.
#[derive(Debug, Clone, Serialize)]
pub struct EngineStatus {
    pub monitoring: bool,
    pub device_name: Option<String>,
    pub format: Option<String>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u16>,
    pub gain_db: f32,
    pub recording: Option<RecordingStatus>,
    pub error: Option<String>,
    /// Kegagalan rekaman terakhir (writer/encoder mati, disk
    /// penuh, stream putus). Bila terisi, `recording` sudah
    /// None: UI wajib membuka kunci tombol rekam dan
    /// menampilkan pesan ini, bukan tetap menunjukkan
    /// "Merekam". Dibersihkan saat rekaman berikutnya berhasil
    /// dimulai.
    pub recording_error: Option<String>,
    /// Ruang bebas disk folder rekaman saat terakhir diperiksa.
    pub disk_free_bytes: Option<u64>,
    /// Peringatan ruang disk menipis, bila ada.
    pub disk_warning: Option<String>,
    /// Mic tidak mengirim potongan audio beberapa detik
    /// (dicabut, berganti perangkat, driver diam) padahal
    /// stream tidak melaporkan galat. UI wajib memperingatkan;
    /// rekaman yang stall berlanjut dihentikan jujur.
    pub mic_stalled: bool,
    /// Detik sejak potongan audio terakhir tiba.
    pub mic_silent_seconds: f64,
    /// Perkiraan loudness terintegrasi sesi (LUFS pendekatan dari
    /// RMS bergerbang, tanpa filter-K BS.1770 — bukan meter LUFS
    /// resmi). Direset saat rekaman dimulai; sebelum live bisa
    /// dipakai memeriksa level bicara. None bila belum ada audio
    /// di atas gerbang hening.
    pub loudness_approx_lufs: Option<f32>,
    /// Detik audio di atas gerbang hening yang masuk hitungan
    /// loudness perkiraan.
    pub loudness_gated_seconds: f64,
}

impl Default for EngineStatus {
    fn default() -> Self {
        Self {
            monitoring: false,
            device_name: None,
            format: None,
            sample_rate: None,
            channels: None,
            gain_db: 0.0,
            recording: None,
            error: None,
            recording_error: None,
            disk_free_bytes: None,
            disk_warning: None,
            mic_stalled: false,
            mic_silent_seconds: 0.0,
            loudness_approx_lufs: None,
            loudness_gated_seconds: 0.0,
        }
    }
}

enum Command {
    StartRecording {
        dir: PathBuf,
        /// Folder pilihan operator: wajib sudah ada dan bisa
        /// ditulis, tidak dibuat diam-diam dan tidak diganti
        /// folder lain bila bermasalah.
        custom_dir: bool,
        format: RecordingFormat,
        /// Jalur FFmpeg pendamping bila ditemukan; wajib ada
        /// untuk format selain WAV.
        ffmpeg: Option<PathBuf>,
        title: String,
        speaker: String,
        reply: Sender<Result<RecordingStatus, String>>,
    },
    StopRecording {
        reply: Sender<Result<RecordingSummary, String>>,
    },
    SetGainDb(f32),
    /// Judul, pemateri, dan penanda bab terbaru dari UI selama
    /// rekaman berjalan; disimpan ke penanda sesi pendamping
    /// agar crash tidak menghilangkan penanda.
    UpdateSessionMeta {
        title: String,
        speaker: String,
        chapters: Vec<editor::ChapterMark>,
    },
    Stop,
}

/// Pegangan mesin sesi. Satu thread memiliki capture mic; perintah
/// rekam/berhenti/gain dikirim lewat kanal, level dikirim lewat
/// callback. Rekaman lokal berjalan di thread yang sama dan tidak
/// bergantung pada jaringan apa pun.
pub struct Engine {
    cmd: Sender<Command>,
    status: Arc<Mutex<EngineStatus>>,
    alive: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl Engine {
    /// Mulai capture dari perangkat terpilih (`None` = bawaan
    /// sistem, angka = indeks, selain itu potongan nama) dan
    /// pantau levelnya. Callback level dipanggil dari thread
    /// mesin; buat callback ringan (kirim event ke UI).
    pub fn start<F>(selector: Option<&str>, on_level: F) -> Result<Self, String>
    where
        F: Fn(LevelEvent) + Send + 'static,
    {
        Self::start_with_hub(selector, AudioHub::new(), on_level)
    }

    pub fn start_with_hub<F>(
        selector: Option<&str>,
        hub: AudioHub,
        on_level: F,
    ) -> Result<Self, String>
    where
        F: Fn(LevelEvent) + Send + 'static,
    {
        let capture = audio_core::start_capture(selector).map_err(|e| e.to_string())?;
        let status = Arc::new(Mutex::new(EngineStatus {
            monitoring: true,
            device_name: Some(capture.device_name.clone()),
            format: Some(capture.format.to_string()),
            sample_rate: Some(capture.format.sample_rate),
            channels: Some(capture.format.channels),
            ..EngineStatus::default()
        }));
        let alive = Arc::new(AtomicBool::new(true));
        let (cmd, cmd_rx) = channel::<Command>();
        let thread_status = status.clone();
        let thread_alive = alive.clone();
        let join = std::thread::spawn(move || {
            run_engine(capture, cmd_rx, thread_status, hub, on_level);
            thread_alive.store(false, Ordering::SeqCst);
        });
        Ok(Self {
            cmd,
            status,
            alive,
            join: Some(join),
        })
    }

    pub fn status(&self) -> EngineStatus {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    pub fn set_gain_db(&self, gain_db: f32) {
        let _ = self
            .cmd
            .send(Command::SetGainDb(gain_db.clamp(-24.0, 24.0)));
    }

    pub fn start_recording(
        &self,
        dir: &Path,
        custom_dir: bool,
        format: RecordingFormat,
        ffmpeg: Option<PathBuf>,
        title: &str,
        speaker: &str,
    ) -> Result<RecordingStatus, String> {
        let (reply, rx) = channel();
        self.cmd
            .send(Command::StartRecording {
                dir: dir.to_path_buf(),
                custom_dir,
                format,
                ffmpeg,
                title: title.to_string(),
                speaker: speaker.to_string(),
                reply,
            })
            .map_err(|_| "mesin audio sudah berhenti".to_string())?;
        rx.recv_timeout(Duration::from_secs(10))
            .map_err(|_| "mesin audio tidak menjawab perintah rekam".to_string())?
    }

    /// Sinkronkan judul, pemateri, dan penanda bab ke rekaman
    /// yang sedang berjalan. Tanpa rekaman berjalan, perintah
    /// ini tidak melakukan apa-apa.
    pub fn update_session_meta(
        &self,
        title: &str,
        speaker: &str,
        chapters: Vec<editor::ChapterMark>,
    ) {
        let _ = self.cmd.send(Command::UpdateSessionMeta {
            title: title.to_string(),
            speaker: speaker.to_string(),
            chapters,
        });
    }

    pub fn stop_recording(&self) -> Result<RecordingSummary, String> {
        let (reply, rx) = channel();
        self.cmd
            .send(Command::StopRecording { reply })
            .map_err(|_| "mesin audio sudah berhenti".to_string())?;
        // Batas ini wajib lebih panjang dari batas finalisasi
        // FFmpeg (20 detik di FfmpegWriter::finalize); bila lebih
        // pendek, UI mengira berhenti gagal padahal mesin masih
        // memfinalisasi dan keadaan tidak pernah bersih di layar.
        rx.recv_timeout(Duration::from_secs(35))
            .map_err(|_| "mesin audio tidak menjawab perintah berhenti".to_string())?
    }

    /// Hentikan monitor. Bila rekaman sedang berjalan, rekaman
    /// difinalisasi dulu agar berkas tetap valid.
    pub fn stop(mut self) {
        let _ = self.cmd.send(Command::Stop);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

/// Penulis rekaman lokal: WAV langsung, format lain lewat
/// proses FFmpeg pendamping yang menerima PCM mentah dari pipa.
/// Cabang ini tidak bergantung jaringan; FFmpeg yang mati di
/// tengah jalan dilaporkan sekali dan tidak menjatuhkan siaran.
enum RecordingWriter {
    Wav(WavWriter16),
    Ffmpeg(FfmpegWriter),
}

impl RecordingWriter {
    fn write_f32(&mut self, samples: &[f32]) -> Result<(), String> {
        match self {
            RecordingWriter::Wav(w) => w
                .write_f32(samples)
                .map(|_| ())
                .map_err(|e| format!("gagal menulis rekaman (disk penuh?): {e}")),
            RecordingWriter::Ffmpeg(w) => w.write_f32(samples),
        }
    }

    fn frames_written(&self) -> u64 {
        match self {
            RecordingWriter::Wav(w) => w.frames_written(),
            RecordingWriter::Ffmpeg(w) => w.frames_written,
        }
    }

    fn duration_seconds(&self, sample_rate: u32) -> f64 {
        if sample_rate == 0 {
            0.0
        } else {
            self.frames_written() as f64 / sample_rate as f64
        }
    }

    fn finalize(self) -> Result<(), String> {
        match self {
            RecordingWriter::Wav(w) => w
                .finalize()
                .map(|_| ())
                .map_err(|e| format!("rekaman gagal difinalisasi: {e}")),
            RecordingWriter::Ffmpeg(w) => w.finalize(),
        }
    }

    /// Periksa kesehatan writer tanpa menulis audio. FFmpeg
    /// yang sudah mati (encoder tidak ada, disk penuh, crash)
    /// ketahuan di sini sesegera mungkin, bukan menunggu pipa
    /// penuh lalu audio dibuang diam-diam. WAV melaporkan galat
    /// pada penulisan itu sendiri (flush tiap potongan).
    fn check_health(&mut self) -> Result<(), String> {
        match self {
            RecordingWriter::Wav(_) => Ok(()),
            RecordingWriter::Ffmpeg(w) => w.check_alive(),
        }
    }
}

/// Penulis format terkompresi lewat FFmpeg: sampel f32 diubah
/// ke PCM 16-bit dan dialirkan ke stdin FFmpeg, yang mengenkode
/// M4A (AAC), MP3, atau FLAC langsung ke berkas tujuan. M4A
/// ditulis terfragmentasi agar berkas tetap bisa diputar walau
/// aplikasi tertutup mendadak di tengah kajian.
struct FfmpegWriter {
    child: Child,
    stdin: Option<ChildStdin>,
    frames_written: u64,
    channels: u16,
    failed: bool,
    /// Pesan kegagalan pertama, dikembalikan pada setiap
    /// penulisan berikutnya agar audio tidak pernah dibuang
    /// diam-diam seolah rekaman masih jalan.
    failure: Option<String>,
    stderr_tail: Arc<Mutex<String>>,
}

impl FfmpegWriter {
    fn spawn(
        ffmpeg: &Path,
        format: RecordingFormat,
        path: &Path,
        sample_rate: u32,
        channels: u16,
        title: &str,
        speaker: &str,
    ) -> Result<Self, String> {
        let mut cmd = hidden_command(ffmpeg);
        cmd.arg("-hide_banner")
            .arg("-loglevel")
            .arg("error")
            .arg("-nostdin")
            .arg("-n")
            .arg("-f")
            .arg("s16le")
            .arg("-ar")
            .arg(sample_rate.to_string())
            .arg("-ac")
            .arg(channels.to_string())
            .arg("-i")
            .arg("pipe:0")
            .arg("-vn");
        match format {
            RecordingFormat::M4a => {
                cmd.arg("-codec:a")
                    .arg("aac")
                    .arg("-b:a")
                    .arg("128k")
                    .arg("-ac")
                    .arg(channels.min(2).to_string())
                    .arg("-ar")
                    .arg(sample_rate.min(96_000).to_string())
                    .arg("-movflags")
                    .arg("+frag_keyframe+empty_moov+default_base_moof")
                    .arg("-f")
                    .arg("mp4");
            }
            RecordingFormat::Mp3 => {
                cmd.arg("-codec:a")
                    .arg("libmp3lame")
                    .arg("-b:a")
                    .arg("128k")
                    .arg("-ac")
                    .arg(channels.min(2).to_string())
                    .arg("-ar")
                    .arg(sample_rate.min(48_000).to_string())
                    .arg("-id3v2_version")
                    .arg("3")
                    .arg("-f")
                    .arg("mp3");
            }
            RecordingFormat::Flac => {
                cmd.arg("-codec:a")
                    .arg("flac")
                    .arg("-compression_level")
                    .arg("5")
                    .arg("-f")
                    .arg("flac");
            }
            RecordingFormat::Wav => unreachable!("WAV tidak lewat FFmpeg"),
        }
        if !title.trim().is_empty() {
            cmd.arg("-metadata").arg(format!("title={}", title.trim()));
        }
        if !speaker.trim().is_empty() {
            cmd.arg("-metadata")
                .arg(format!("artist={}", speaker.trim()));
        }
        // Tanggal metadata memakai tanggal lokal operator,
        // bukan UTC.
        let date = chrono::Local::now().format("%Y-%m-%d").to_string();
        cmd.arg("-metadata").arg(format!("date={date}"));
        cmd.arg(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| {
            format!(
                "FFmpeg gagal dijalankan untuk rekaman {}: {e}",
                format.label()
            )
        })?;
        let stdin = child.stdin.take();
        let stderr_tail = Arc::new(Mutex::new(String::new()));
        if let Some(mut err) = child.stderr.take() {
            let tail = stderr_tail.clone();
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                loop {
                    match err.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            if let Ok(mut t) = tail.lock() {
                                t.push_str(&String::from_utf8_lossy(&buf[..n]));
                                if t.len() > 2000 {
                                    let cut = t.len() - 2000;
                                    t.drain(..cut);
                                }
                            }
                        }
                    }
                }
            });
        }
        let mut writer = Self {
            child,
            stdin,
            frames_written: 0,
            channels,
            failed: false,
            failure: None,
            stderr_tail,
        };
        // Encoder yang tidak ada / berkas tujuan tidak bisa
        // dibuat membuat FFmpeg mati nyaris seketika; beri
        // kesempatan singkat agar kegagalan itu dilaporkan saat
        // mulai, bukan sesudah operator mengira rekaman jalan.
        // Proses sehat tidak menunggu: pemeriksaan hanya
        // menunggu bila prosesnya memang sudah berhenti.
        for _ in 0..10 {
            match writer.child.try_wait() {
                Ok(Some(_)) => {
                    if let Err(e) = writer.check_alive() {
                        drop(writer.stdin.take());
                        let _ = writer.child.kill();
                        let _ = writer.child.wait();
                        // Berkas tujuan kosong/setengah jadi dari
                        // kegagalan saat mulai tidak ditinggalkan
                        // di arsip seolah rekaman.
                        let _ = fs::remove_file(path);
                        return Err(e);
                    }
                    break;
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(10)),
                Err(_) => break,
            }
        }
        Ok(writer)
    }

    /// Baris terakhir stderr FFmpeg, ringkas untuk pesan galat.
    fn stderr_last_line(&self) -> String {
        self.stderr_tail
            .lock()
            .map(|t| {
                t.lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .last()
                    .unwrap_or("")
                    .to_string()
            })
            .unwrap_or_default()
    }

    fn mark_failed(&mut self, message: String) -> String {
        self.failed = true;
        if self.failure.is_none() {
            self.failure = Some(message);
        }
        self.failure.clone().unwrap_or_default()
    }

    /// FFmpeg yang sudah berhenti di tengah rekaman adalah
    /// kegagalan rekaman, dilaporkan sekarang juga dengan
    /// status proses dan baris stderr terakhirnya.
    fn check_alive(&mut self) -> Result<(), String> {
        if self.failed {
            return Err(self
                .failure
                .clone()
                .unwrap_or_else(|| "FFmpeg rekaman sudah gagal".to_string()));
        }
        match self.child.try_wait() {
            Ok(Some(status)) => {
                // Beri thread penampung stderr kesempatan
                // menguras pipa sebelum membaca ekornya.
                std::thread::sleep(Duration::from_millis(20));
                let tail = self.stderr_last_line();
                let message = if tail.is_empty() {
                    format!(
                        "FFmpeg rekaman berhenti di tengah jalan ({status}); berkas sebagian tersimpan, siaran tetap jalan"
                    )
                } else {
                    format!(
                        "FFmpeg rekaman berhenti di tengah jalan ({status}): {tail}; berkas sebagian tersimpan, siaran tetap jalan"
                    )
                };
                Err(self.mark_failed(message))
            }
            Ok(None) => Ok(()),
            Err(e) => {
                Err(self.mark_failed(format!("keadaan FFmpeg rekaman tidak bisa diperiksa: {e}")))
            }
        }
    }

    fn write_f32(&mut self, samples: &[f32]) -> Result<(), String> {
        // Periksa dulu sebelum menulis: menulis ke pipa proses
        // yang sudah mati bisa terlihat berhasil selama buffer
        // pipa belum penuh, dan audio hilang diam-diam.
        self.check_alive()?;
        let channels = self.channels.max(1) as usize;
        let frames = samples.len() / channels;
        let mut buf = Vec::with_capacity(frames * channels * 2);
        for &s in &samples[..frames * channels] {
            let v = (s.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16;
            buf.extend_from_slice(&v.to_le_bytes());
        }
        let Some(stdin) = self.stdin.as_mut() else {
            return Err(self.mark_failed("pipa FFmpeg rekaman sudah tertutup".to_string()));
        };
        match stdin.write_all(&buf).and_then(|()| stdin.flush()) {
            Ok(()) => {
                self.frames_written += frames as u64;
                Ok(())
            }
            Err(e) => {
                let tail = self.stderr_last_line();
                let message = if tail.is_empty() {
                    format!(
                        "FFmpeg rekaman berhenti di tengah jalan ({e}); siaran tetap jalan, berkas sebagian tersimpan"
                    )
                } else {
                    format!(
                        "FFmpeg rekaman berhenti di tengah jalan ({e}): {tail}; siaran tetap jalan, berkas sebagian tersimpan"
                    )
                };
                Err(self.mark_failed(message))
            }
        }
    }

    fn finalize(mut self) -> Result<(), String> {
        if self.failed {
            // Sudah gagal: jangan menunggu batas finalisasi
            // penuh, hentikan prosesnya dan laporkan penyebab
            // pertamanya. Keadaan pemanggil tetap dibersihkan.
            drop(self.stdin.take());
            let _ = self.child.kill();
            let _ = self.child.wait();
            return Err(self.failure.clone().unwrap_or_else(|| {
                "rekaman gagal difinalisasi oleh FFmpeg; berkas sebagian tetap tersimpan"
                    .to_string()
            }));
        }
        // Tutup pipa: FFmpeg menyelesaikan enkode dan menulis
        // penutup berkasnya sendiri.
        drop(self.stdin.take());
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut timed_out = false;
        let status = loop {
            match self.child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) => {
                    if Instant::now() >= deadline {
                        timed_out = true;
                        let _ = self.child.kill();
                        break self.child.wait().ok();
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(_) => break None,
            }
        };
        match status {
            Some(s) if s.success() && !timed_out => Ok(()),
            _ => {
                std::thread::sleep(Duration::from_millis(20));
                let tail = self.stderr_last_line();
                if timed_out {
                    Err(
                        "rekaman gagal difinalisasi: FFmpeg tidak selesai dalam 20 detik dan dihentikan; berkas sebagian tetap tersimpan"
                            .to_string(),
                    )
                } else if tail.is_empty() {
                    Err(
                        "rekaman gagal difinalisasi oleh FFmpeg; berkas sebagian tetap tersimpan"
                            .to_string(),
                    )
                } else {
                    Err(format!("rekaman gagal difinalisasi oleh FFmpeg: {tail}"))
                }
            }
        }
    }
}

/// Ruang bebas minimum untuk berani memulai rekaman. Di bawah
/// ini rekaman ditolak dengan pesan jujur sebelum berkas dibuat,
/// bukan gagal di tengah kajian.
pub const MIN_DISK_FREE_TO_START_BYTES: u64 = 50 * 1024 * 1024;
/// Selama rekaman berjalan, ruang bebas di bawah ini memicu
/// penghentian jujur dan finalisasi berkas sebagian selagi
/// masih ada ruang untuk penutup berkasnya.
pub const CRITICAL_DISK_FREE_BYTES: u64 = 10 * 1024 * 1024;

/// Ruang bebas (byte) pada disk yang memuat `dir`, tanpa crate
/// tambahan: Windows memakai GetDiskFreeSpaceExW lewat FFI
/// sistem, Unix membaca keluaran `df -kP`. None bila tidak bisa
/// diperiksa; pemanggil tidak boleh mengarang angka.
pub fn disk_free_bytes(dir: &Path) -> Option<u64> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        extern "system" {
            fn GetDiskFreeSpaceExW(
                directory_name: *const u16,
                free_bytes_available_to_caller: *mut u64,
                total_number_of_bytes: *mut u64,
                total_number_of_free_bytes: *mut u64,
            ) -> i32;
        }
        let wide: Vec<u16> = dir
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut free_to_caller: u64 = 0;
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut free_to_caller,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if ok != 0 {
            return Some(free_to_caller);
        }
        None
    }
    #[cfg(not(windows))]
    {
        let output = std::process::Command::new("df")
            .arg("-kP")
            .arg(dir)
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        parse_df_available_bytes(&String::from_utf8_lossy(&output.stdout))
    }
}

/// Ambil kolom Available (blok 1K) dari keluaran `df -kP`.
/// Kolom kapasitas berbentuk `NN%`; kolom tepat sebelumnya
/// adalah ruang bebas, jadi nama filesystem/mount yang
/// mengandung spasi tidak menggeser hasil.
#[cfg(not(windows))]
fn parse_df_available_bytes(text: &str) -> Option<u64> {
    let line = text.lines().filter(|l| !l.trim().is_empty()).last()?;
    let fields: Vec<&str> = line.split_whitespace().collect();
    let capacity_at = fields.iter().position(|f| f.ends_with('%'))?;
    if capacity_at == 0 {
        return None;
    }
    let available_kb: u64 = fields[capacity_at - 1].parse().ok()?;
    Some(available_kb.saturating_mul(1024))
}

/// Keputusan ruang disk sebelum mulai rekaman: galat bila
/// terlalu sempit untuk memulai, peringatan bila kira-kira
/// tidak cukup satu jam untuk format terpilih, None bila lega
/// atau ruang bebas tidak diketahui.
fn disk_space_verdict(
    free_bytes: Option<u64>,
    format: RecordingFormat,
    sample_rate: u32,
    channels: u16,
) -> Result<Option<String>, String> {
    let Some(free) = free_bytes else {
        return Ok(None);
    };
    let free_mb = free as f64 / (1024.0 * 1024.0);
    if free < MIN_DISK_FREE_TO_START_BYTES {
        return Err(format!(
            "Ruang disk folder rekaman tinggal {free_mb:.0} MB, terlalu sempit untuk memulai rekaman {}. Kosongkan ruang atau pilih folder lain di Pengaturan. Rekaman tidak dimulai.",
            format.label()
        ));
    }
    let per_hour = format.approx_bytes_per_hour(sample_rate, channels);
    if free < per_hour {
        let menit = free as f64 / per_hour.max(1) as f64 * 60.0;
        return Ok(Some(format!(
            "Ruang disk tinggal {free_mb:.0} MB; format {} kira-kira hanya cukup {menit:.0} menit. Kosongkan ruang atau ganti format yang lebih ramping.",
            format.label()
        )));
    }
    Ok(None)
}

struct ActiveRecording {
    writer: RecordingWriter,
    path: PathBuf,
    file_name: String,
    title: String,
    speaker: String,
    started_unix: u64,
    started: Instant,
    channels: u16,
    sample_rate: u32,
    format: RecordingFormat,
    /// Tanggal lokal (bukan UTC) saat rekaman dimulai, untuk
    /// penanda sesi pendamping.
    date: String,
    /// Potongan hilang capture saat rekaman ini dimulai, agar
    /// angka yang dilaporkan adalah milik rekaman ini saja.
    dropped_at_start: u64,
    disk_free_bytes: Option<u64>,
    disk_warning: Option<String>,
    /// Gagal simpan penanda sesi terakhir, bila ada.
    meta_warning: Option<String>,
    /// Penanda bab sesi ini dari UI, disimpan berkala ke
    /// penanda pendamping.
    chapters: Vec<editor::ChapterMark>,
    last_disk_check: Instant,
    last_meta_sync: Instant,
}

impl ActiveRecording {
    fn status(&self, dropped: u64) -> RecordingStatus {
        let on_disk = fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0);
        let estimate = match self.format {
            RecordingFormat::Wav => 44 + self.writer.frames_written() * self.channels as u64 * 2,
            RecordingFormat::M4a | RecordingFormat::Mp3 => {
                (self.writer.duration_seconds(self.sample_rate) * 16_000.0) as u64
            }
            RecordingFormat::Flac => on_disk,
        };
        let dropped_here = dropped.saturating_sub(self.dropped_at_start);
        let mut warnings: Vec<String> = Vec::new();
        if dropped_here > 0 {
            warnings.push(format!(
                "{dropped_here} potongan audio hilang selama rekaman ini (penerima terlalu lambat); hasil rekaman berlubang di titik itu"
            ));
        }
        if let Some(w) = &self.meta_warning {
            warnings.push(w.clone());
        }
        RecordingStatus {
            path: self.path.to_string_lossy().into_owned(),
            file_name: self.file_name.clone(),
            title: self.title.clone(),
            speaker: self.speaker.clone(),
            started_unix: self.started_unix,
            elapsed_seconds: self.started.elapsed().as_secs_f64(),
            size_bytes: on_disk.max(estimate),
            dropped_chunks: dropped_here,
            format: self.format.label().to_string(),
            disk_free_bytes: self.disk_free_bytes,
            disk_warning: self.disk_warning.clone(),
            disk_estimated_minutes: self.disk_free_bytes.map(|free| {
                free as f64
                    / self
                        .format
                        .approx_bytes_per_hour(self.sample_rate, self.channels)
                        .max(1) as f64
                    * 60.0
            }),
            warning: if warnings.is_empty() {
                None
            } else {
                Some(warnings.join(" "))
            },
        }
    }
}

/// Catat kegagalan rekaman ke status bersama: rekaman dianggap
/// tidak berjalan lagi (UI membuka kunci), penyebabnya jujur di
/// `error` dan `recording_error`.
fn note_recording_failure(status: &Arc<Mutex<EngineStatus>>, message: &str) {
    if let Ok(mut s) = status.lock() {
        s.recording = None;
        s.error = Some(message.to_string());
        s.recording_error = Some(message.to_string());
    }
}

/// Hentikan rekaman aktif karena kegagalan (writer/encoder mati,
/// disk kritis, stream putus): berkas sebagian dicoba
/// difinalisasi, keadaan SELALU dibersihkan sehingga operator
/// bisa mulai rekaman lagi, dan penyebabnya masuk status.
/// Mengembalikan pesan kegagalan lengkapnya.
fn fail_active_recording(
    recording: &mut Option<ActiveRecording>,
    status: &Arc<Mutex<EngineStatus>>,
    dropped: u64,
    cause: String,
) -> String {
    let Some(rec) = recording.take() else {
        note_recording_failure(status, &cause);
        return cause;
    };
    let message = match finalize_recording(rec, dropped) {
        Ok(summary) => format!(
            "{cause} Rekaman sebagian tersimpan sebagai {} ({:.0} detik).",
            summary.file_name, summary.duration_seconds
        ),
        Err(e) if e == cause => cause,
        Err(e) => format!("{cause} Finalisasi berkas sebagian juga gagal: {e}"),
    };
    note_recording_failure(status, &message);
    message
}

/// Perintah berhenti dari operator. Keadaan dibersihkan dan
/// status disinkronkan SEBELUM jawaban dikirim, berhasil atau
/// gagal finalisasi, jadi UI tidak pernah terkunci di keadaan
/// "Merekam" dan rekaman berikutnya bisa langsung dimulai.
fn stop_active_recording(
    recording: &mut Option<ActiveRecording>,
    status: &Arc<Mutex<EngineStatus>>,
    dropped: u64,
) -> Result<RecordingSummary, String> {
    match recording.take() {
        None => {
            if let Ok(mut s) = status.lock() {
                s.recording = None;
            }
            Err("tidak ada rekaman yang berjalan".to_string())
        }
        Some(rec) => match finalize_recording(rec, dropped) {
            Ok(summary) => {
                if let Ok(mut s) = status.lock() {
                    s.recording = None;
                    s.recording_error = None;
                }
                Ok(summary)
            }
            Err(e) => {
                note_recording_failure(status, &e);
                Err(e)
            }
        },
    }
}

fn run_engine<F>(
    capture: CaptureHandle,
    cmd_rx: Receiver<Command>,
    status: Arc<Mutex<EngineStatus>>,
    hub: AudioHub,
    on_level: F,
) where
    F: Fn(LevelEvent),
{
    let sample_rate = capture.format.sample_rate;
    let channels = capture.format.channels;
    let mut gain_db = 0.0f32;
    let mut recording: Option<ActiveRecording> = None;
    let mut agg_peak = 0.0f32;
    // Loudness perkiraan sesi (phase 2): direset saat rekaman
    // dimulai, sebelum itu mengukur level bicara pemeriksaan.
    let mut loudness = LoudnessAccumulator::default();
    let mut agg_rms_sq = 0.0f64;
    let mut agg_count = 0usize;
    let mut last_level_emit = Instant::now();
    let mut last_status_sync = Instant::now();
    let mut stream_error_reported = false;
    // Deteksi mic stall: potongan audio terakhir tiba kapan.
    // Hening (suara kosong) tetap mengirim potongan; tidak ada
    // potongan sama sekali berarti perangkat/driver berhenti.
    let engine_started = Instant::now();
    let mut last_chunk_at = Instant::now();
    let mut mic_stall_reported = false;

    'outer: loop {
        // Perintah operator didahulukan, tidak memblokir capture.
        loop {
            match cmd_rx.try_recv() {
                Ok(Command::StartRecording {
                    dir,
                    custom_dir,
                    format,
                    ffmpeg,
                    title,
                    speaker,
                    reply,
                }) => {
                    let result = if recording.is_some() {
                        Err("rekaman sudah berjalan".to_string())
                    } else {
                        start_recording_file(
                            &dir,
                            custom_dir,
                            format,
                            ffmpeg.as_deref(),
                            &title,
                            &speaker,
                            sample_rate,
                            channels,
                        )
                        .map(|mut rec| {
                            rec.dropped_at_start = capture.dropped_chunks();
                            let st = rec.status(capture.dropped_chunks());
                            if let Ok(mut s) = status.lock() {
                                s.recording = Some(st.clone());
                                s.recording_error = None;
                                s.error = None;
                                s.disk_free_bytes = rec.disk_free_bytes;
                                s.disk_warning = rec.disk_warning.clone();
                            }
                            recording = Some(rec);
                            st
                        })
                    };
                    if result.is_ok() {
                        loudness.reset();
                    }
                    if let Err(e) = &result {
                        if recording.is_none() {
                            note_recording_failure(&status, e);
                        }
                    }
                    let _ = reply.send(result);
                }
                Ok(Command::StopRecording { reply }) => {
                    let result =
                        stop_active_recording(&mut recording, &status, capture.dropped_chunks());
                    let _ = reply.send(result);
                }
                Ok(Command::UpdateSessionMeta {
                    title,
                    speaker,
                    chapters,
                }) => {
                    if let Some(rec) = recording.as_mut() {
                        if !title.trim().is_empty() {
                            rec.title = title;
                        }
                        rec.speaker = speaker;
                        rec.chapters = chapters;
                        rec.last_meta_sync = Instant::now();
                        rec.meta_warning = write_session_meta(rec)
                            .err()
                            .map(|e| format!("penanda sesi gagal disimpan: {e}"));
                    }
                }
                Ok(Command::SetGainDb(db)) => {
                    gain_db = db;
                    if let Ok(mut s) = status.lock() {
                        s.gain_db = db;
                    }
                }
                Ok(Command::Stop) => break 'outer,
                Err(_) => break,
            }
        }

        match capture.receiver.recv_timeout(Duration::from_millis(50)) {
            Ok(chunk) => {
                last_chunk_at = Instant::now();
                if mic_stall_reported {
                    mic_stall_reported = false;
                    if let Ok(mut s) = status.lock() {
                        s.mic_stalled = false;
                        s.mic_silent_seconds = 0.0;
                        if s.recording.is_none() {
                            s.error = None;
                        }
                    }
                }
                let gain = 10f32.powf(gain_db / 20.0);
                let scaled: Vec<f32> = if (gain - 1.0).abs() < f32::EPSILON {
                    chunk
                } else {
                    chunk.iter().map(|s| s * gain).collect()
                };
                let level = level_of(&scaled);
                loudness.add_chunk(level.rms, scaled.len());
                agg_peak = agg_peak.max(level.peak);
                agg_rms_sq += (level.rms as f64).powi(2) * scaled.len() as f64;
                agg_count += scaled.len();
                // Kegagalan tulis membuka kunci UI seketika:
                // rekaman dihentikan jujur, berkas sebagian
                // difinalisasi, audio tidak dibuang diam-diam
                // di belakang tampilan "Merekam".
                let write_error = recording
                    .as_mut()
                    .and_then(|rec| rec.writer.write_f32(&scaled).err());
                if let Some(e) = write_error {
                    fail_active_recording(&mut recording, &status, capture.dropped_chunks(), e);
                }
                // Cabang siaran menerima potongan yang sama; hub
                // tidak pernah memblokir thread rekaman.
                let chunk: AudioChunk = Arc::new(scaled);
                hub.publish(chunk);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                let cause =
                    "stream audio terputus (perangkat dicabut?); rekaman dihentikan".to_string();
                if recording.is_some() {
                    fail_active_recording(&mut recording, &status, capture.dropped_chunks(), cause);
                } else if let Ok(mut s) = status.lock() {
                    s.error = Some(cause);
                }
                break;
            }
        }

        if last_level_emit.elapsed() >= Duration::from_millis(66) {
            let rms = if agg_count > 0 {
                (agg_rms_sq / agg_count as f64).sqrt() as f32
            } else {
                0.0
            };
            on_level(LevelEvent {
                peak_dbfs: audio_core::amplitude_to_dbfs(agg_peak),
                rms_dbfs: audio_core::amplitude_to_dbfs(rms),
                clipping: agg_peak >= 0.999,
            });
            agg_peak = 0.0;
            agg_rms_sq = 0.0;
            agg_count = 0;
            last_level_emit = Instant::now();
        }

        if last_status_sync.elapsed() >= Duration::from_millis(250) {
            if let Ok(mut s) = status.lock() {
                s.loudness_approx_lufs = loudness.approx_lufs();
                s.loudness_gated_seconds = loudness.gated_seconds(sample_rate, channels);
            }
            // Mic stall tanpa galat stream: tidak ada potongan
            // audio >3 detik (masa tenggang awal 3 detik).
            // Peringatan tampil; rekaman dihentikan jujur pada
            // >8 detik agar tidak terlihat jalan padahal kosong.
            let silent = last_chunk_at.elapsed().as_secs_f64();
            let stalled = engine_started.elapsed() >= Duration::from_secs(3) && silent >= 3.0;
            if stalled && !mic_stall_reported {
                mic_stall_reported = true;
                if let Ok(mut s) = status.lock() {
                    s.mic_stalled = true;
                    s.error = Some(
                        "Mikrofon tidak mengirim audio beberapa detik. Periksa mic, kabel/receiver, dan perangkat terpilih."
                            .to_string(),
                    );
                }
            }
            if let Ok(mut s) = status.lock() {
                s.mic_silent_seconds = if stalled { silent } else { 0.0 };
                s.mic_stalled = stalled;
            }
            if stalled && silent >= 8.0 && recording.is_some() {
                fail_active_recording(
                    &mut recording,
                    &status,
                    capture.dropped_chunks(),
                    "Mikrofon berhenti mengirim audio lebih dari 8 detik (dicabut atau berganti perangkat?); rekaman dihentikan agar tidak kosong diam-diam.".to_string(),
                );
            }
            // Galat stream perangkat: bisa berhenti mengirim
            // sampel tanpa menutup kanal, jadi diperiksa berkala.
            if !stream_error_reported {
                if let Some(err) = capture.stream_error() {
                    stream_error_reported = true;
                    if recording.is_some() {
                        fail_active_recording(
                            &mut recording,
                            &status,
                            capture.dropped_chunks(),
                            format!("{err}; rekaman dihentikan agar tidak terlihat jalan padahal audio tidak masuk"),
                        );
                    } else if let Ok(mut s) = status.lock() {
                        s.error = Some(err);
                    }
                }
            }
            // Encoder mati ketahuan walau tidak ada potongan
            // audio yang masuk untuk ditulis.
            let health_error = recording
                .as_mut()
                .and_then(|rec| rec.writer.check_health().err());
            if let Some(e) = health_error {
                fail_active_recording(&mut recording, &status, capture.dropped_chunks(), e);
            }
            // Ruang disk diperiksa berkala selama rekaman:
            // peringatan menipis masuk status, ruang kritis
            // menghentikan rekaman jujur selagi berkas sebagian
            // masih bisa difinalisasi.
            let disk_critical = match recording.as_mut() {
                Some(rec) if rec.last_disk_check.elapsed() >= Duration::from_secs(5) => {
                    rec.last_disk_check = Instant::now();
                    if let Some(parent) = rec.path.parent() {
                        rec.disk_free_bytes = disk_free_bytes(parent);
                    }
                    rec.disk_warning = match disk_space_verdict(
                        rec.disk_free_bytes,
                        rec.format,
                        sample_rate,
                        channels,
                    ) {
                        Ok(warning) => warning,
                        Err(_) => Some("Ruang disk folder rekaman hampir habis.".to_string()),
                    };
                    if let Ok(mut s) = status.lock() {
                        s.disk_free_bytes = rec.disk_free_bytes;
                        s.disk_warning = rec.disk_warning.clone();
                    }
                    match rec.disk_free_bytes {
                        Some(free) if free < CRITICAL_DISK_FREE_BYTES => Some(format!(
                            "Ruang disk folder rekaman tinggal {:.0} MB; rekaman dihentikan sebelum disk benar-benar penuh",
                            free as f64 / (1024.0 * 1024.0)
                        )),
                        _ => None,
                    }
                }
                _ => None,
            };
            if let Some(cause) = disk_critical {
                fail_active_recording(&mut recording, &status, capture.dropped_chunks(), cause);
            }
            // Penanda sesi diperbarui berkala secara atomik;
            // gagal simpan menjadi peringatan status, bukan
            // ditelan dan bukan menghentikan audio.
            if let Some(rec) = recording.as_mut() {
                if rec.last_meta_sync.elapsed() >= Duration::from_secs(30) {
                    rec.last_meta_sync = Instant::now();
                    rec.meta_warning = write_session_meta(rec)
                        .err()
                        .map(|e| format!("penanda sesi gagal disimpan berkala: {e}"));
                }
            }
            if let Ok(mut s) = status.lock() {
                s.recording = recording
                    .as_ref()
                    .map(|rec| rec.status(capture.dropped_chunks()));
            }
            last_status_sync = Instant::now();
        }
    }

    // Penghentian normal: finalisasi rekaman yang masih jalan.
    // Kegagalannya tetap masuk status, tidak ditelan.
    if let Some(rec) = recording.take() {
        if let Err(e) = finalize_recording(rec, capture.dropped_chunks()) {
            note_recording_failure(&status, &e);
        }
    }
    if let Ok(mut s) = status.lock() {
        s.monitoring = false;
        s.recording = None;
    }
    drop(capture);
}

fn start_recording_file(
    dir: &Path,
    custom_dir: bool,
    format: RecordingFormat,
    ffmpeg: Option<&Path>,
    title: &str,
    speaker: &str,
    sample_rate: u32,
    channels: u16,
) -> Result<ActiveRecording, String> {
    if format.needs_ffmpeg() && ffmpeg.is_none() {
        return Err(format!(
            "Format {} membutuhkan FFmpeg yang belum ada. Pasang FFmpeg di Pengaturan, atau ganti format rekaman ke WAV yang jalan tanpa FFmpeg. Rekaman tidak dimulai.",
            format.label()
        ));
    }
    if custom_dir {
        // Folder pilihan operator tidak dibuat ulang diam-diam
        // bila hilang, dan rekaman tidak dialihkan ke folder lain.
        validate_recordings_dir(dir)?;
    } else {
        fs::create_dir_all(dir).map_err(|e| format!("folder rekaman tidak bisa dibuat: {e}"))?;
    }
    // Ruang disk diperiksa sebelum berkas dibuat: terlalu
    // sempit ditolak jujur di sini, menipis menjadi peringatan
    // di status rekaman.
    let disk_free = disk_free_bytes(dir);
    let disk_warning = disk_space_verdict(disk_free, format, sample_rate, channels)?;
    let now_local = chrono::Local::now();
    let stamp = now_local.format("%Y-%m-%d_%H%M").to_string();
    let date = now_local.format("%Y-%m-%d").to_string();
    let base = format!("{stamp}_{}", slugify(title));
    let ext = format.extension();
    // Nama unik juga terhadap penanda sesi pendampingnya, agar
    // rekaman format lain pada menit dan judul yang sama tidak
    // menimpa penanda rekaman sebelumnya.
    let mut path = dir.join(format!("{base}.{ext}"));
    let mut n = 2;
    while path.exists()
        || dir
            .join(format!(
                "{}.kalam.json",
                path.file_stem().unwrap_or_default().to_string_lossy()
            ))
            .exists()
    {
        path = dir.join(format!("{base}-{n}.{ext}"));
        n += 1;
    }
    let writer = match format {
        RecordingFormat::Wav => RecordingWriter::Wav(
            WavWriter16::create(&path, sample_rate, channels)
                .map_err(|e| format!("berkas rekaman tidak bisa dibuat: {e}"))?,
        ),
        _ => RecordingWriter::Ffmpeg(FfmpegWriter::spawn(
            ffmpeg.expect("FFmpeg sudah diperiksa di atas"),
            format,
            &path,
            sample_rate,
            channels,
            title,
            speaker,
        )?),
    };
    let mut rec = ActiveRecording {
        file_name: path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        writer,
        path,
        title: title.to_string(),
        speaker: speaker.to_string(),
        started_unix: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        started: Instant::now(),
        channels,
        sample_rate,
        format,
        date,
        dropped_at_start: 0,
        disk_free_bytes: disk_free,
        disk_warning,
        meta_warning: None,
        chapters: Vec::new(),
        last_disk_check: Instant::now(),
        last_meta_sync: Instant::now(),
    };
    // Penanda sesi ditulis sejak awal (atomik) dan diperbarui
    // berkala selama rekaman, jadi crash meninggalkan judul,
    // pemateri, tanggal lokal, dan durasi terakhir di samping
    // berkas parsialnya. Gagal simpan tidak menghentikan audio,
    // tetapi menjadi peringatan status, bukan ditelan.
    rec.meta_warning = write_session_meta(&rec)
        .err()
        .map(|e| format!("penanda sesi gagal disimpan: {e}"));
    Ok(rec)
}

/// Tulis/perbarui penanda sesi pendamping (`<nama>.kalam.json`)
/// secara atomik lewat editor::write_meta. Penanda bab yang
/// mungkin sudah disimpan operator selama rekaman berjalan
/// dipertahankan; tanggal memakai tanggal lokal mulai rekaman.
fn write_session_meta(rec: &ActiveRecording) -> Result<(), String> {
    let mut meta = editor::read_meta(&rec.path);
    meta.title = rec.title.clone();
    meta.speaker = rec.speaker.clone();
    meta.date = rec.date.clone();
    meta.duration_seconds = rec.writer.duration_seconds(rec.sample_rate);
    if !rec.chapters.is_empty() {
        meta.chapters = rec.chapters.clone();
    }
    editor::write_meta(&rec.path, &meta)
}

fn finalize_recording(rec: ActiveRecording, dropped: u64) -> Result<RecordingSummary, String> {
    let path = rec.path.clone();
    let file_name = rec.file_name.clone();
    let duration = rec.writer.duration_seconds(rec.sample_rate);
    let dropped_here = dropped.saturating_sub(rec.dropped_at_start);
    // Penanda sesi terakhir ditulis apa pun hasil finalisasi
    // audionya, agar berkas sebagian tetap beridentitas.
    let meta_result = write_session_meta(&rec);
    let finalize_result = rec.writer.finalize();
    match finalize_result {
        Ok(()) => {
            let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            Ok(RecordingSummary {
                path: path.to_string_lossy().into_owned(),
                file_name,
                duration_seconds: duration,
                size_bytes: size,
                dropped_chunks: dropped_here,
                warning: meta_result.err().map(|e| {
                    format!("rekaman tersimpan, tetapi penanda sesi gagal diperbarui: {e}")
                }),
            })
        }
        Err(e) => Err(match meta_result {
            Ok(()) => e,
            Err(meta_e) => format!("{e} Penanda sesi juga gagal diperbarui: {meta_e}"),
        }),
    }
}

/// Judul kajian menjadi potongan nama berkas yang aman.
pub fn slugify(title: &str) -> String {
    let mut out = String::new();
    let mut last_dash = true;
    for ch in title.chars() {
        let c = ch.to_ascii_lowercase();
        if c.is_ascii_alphanumeric() {
            out.push(c);
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
        if out.len() >= 60 {
            break;
        }
    }
    let slug = out.trim_matches('-').to_string();
    if slug.is_empty() {
        "kajian".to_string()
    } else {
        slug
    }
}

/// Folder rekaman bawaan: Documents/Kalam/rekaman.
/// `KALAM_RECORDINGS_DIR` menimpanya (untuk uji); nama lama
/// `SIARKAJIAN_RECORDINGS_DIR` tetap diterima.
/// Migrasi nama lama: bila Documents/Kalam belum ada tetapi
/// Documents/SiarKajian ada, folder lama diganti namanya menjadi
/// Kalam agar rekaman lama tidak hilang dari daftar. Bila keduanya
/// ada atau penggantian nama gagal, folder lama tetap dipakai apa
/// adanya (data tidak pernah dipindah paksa atau dihapus).
pub fn default_recordings_dir() -> PathBuf {
    for var in ["KALAM_RECORDINGS_DIR", "SIARKAJIAN_RECORDINGS_DIR"] {
        if let Ok(dir) = std::env::var(var) {
            if !dir.trim().is_empty() {
                return PathBuf::from(dir);
            }
        }
    }
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    recordings_dir_in_documents(&home.join("Documents"))
}

/// Folder rekaman yang dipakai: pilihan operator bila ada,
/// selain itu folder bawaan. Nilai kedua `true` bila pilihan
/// operator (custom), agar pemanggil tahu folder itu tidak
/// boleh dibuat ulang atau diganti diam-diam.
pub fn effective_recordings_dir(choice: Option<&str>) -> (PathBuf, bool) {
    match choice.map(str::trim).filter(|c| !c.is_empty()) {
        Some(dir) => (PathBuf::from(dir), true),
        None => (default_recordings_dir(), false),
    }
}

/// Keadaan folder rekaman pilihan operator untuk ditampilkan
/// jujur di antarmuka, tanpa uji tulis: `None` bila folder ada,
/// selain itu kode "missing" atau "not_directory".
pub fn recordings_dir_problem(dir: &Path) -> Option<&'static str> {
    match fs::metadata(dir) {
        Ok(meta) if meta.is_dir() => None,
        Ok(_) => Some("not_directory"),
        Err(_) => Some("missing"),
    }
}

/// Pastikan folder rekaman pilihan operator ada dan benar-benar
/// bisa ditulis (uji berkas kecil yang langsung dihapus).
/// Galatnya menyebut jalurnya dan jalan keluarnya; rekaman
/// tidak pernah dimulai ke folder lain sebagai gantinya.
pub fn validate_recordings_dir(dir: &Path) -> Result<(), String> {
    let shown = dir.to_string_lossy();
    match fs::metadata(dir) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => {
            return Err(format!(
                "Folder rekaman bukan folder: {shown}. Pilih folder lain atau kembali ke folder bawaan di Pengaturan. Rekaman tidak dimulai ke folder lain."
            ));
        }
        Err(_) => {
            return Err(format!(
                "Folder rekaman tidak ditemukan: {shown}. Pilih folder lain atau kembali ke folder bawaan di Pengaturan. Rekaman tidak dimulai ke folder lain."
            ));
        }
    }
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let probe = dir.join(format!(
        ".kalam-uji-tulis-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let hasil = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .and_then(|mut f| {
            use std::io::Write;
            f.write_all(b"kalam")
        });
    let _ = fs::remove_file(&probe);
    hasil.map_err(|e| {
        format!(
            "Folder rekaman tidak bisa ditulis: {shown} ({e}). Pilih folder lain atau kembali ke folder bawaan di Pengaturan. Rekaman tidak dimulai ke folder lain."
        )
    })
}

fn recordings_dir_in_documents(documents: &Path) -> PathBuf {
    let baru = documents.join("Kalam");
    let lama = documents.join("SiarKajian");
    if !baru.exists() && lama.exists() {
        if fs::rename(&lama, &baru).is_err() {
            return lama.join("rekaman");
        }
    }
    baru.join("rekaman")
}

/// Satu berkas rekaman lokal untuk daftar arsip.
#[derive(Debug, Clone, Serialize)]
pub struct RecordingFile {
    pub path: String,
    pub file_name: String,
    pub title: String,
    pub size_bytes: u64,
    pub modified_unix: u64,
    pub duration_seconds: Option<f64>,
    pub kind: String,
}

/// Daftar rekaman M4A/MP3/FLAC/WAV di folder, terbaru dulu.
pub fn list_recordings(dir: &Path) -> Vec<RecordingFile> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !RECORDING_EXTENSIONS.contains(&ext.as_str()) {
            continue;
        }
        let meta = entry.metadata().ok();
        let file_name = entry.file_name().to_string_lossy().into_owned();
        out.push(RecordingFile {
            title: title_from_file_name(&file_name),
            duration_seconds: recording_duration_seconds(&path, &ext),
            size_bytes: meta.as_ref().map(|m| m.len()).unwrap_or(0),
            modified_unix: meta
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0),
            path: path.to_string_lossy().into_owned(),
            file_name,
            kind: ext.to_ascii_uppercase(),
        });
    }
    out.sort_by(|a, b| b.modified_unix.cmp(&a.modified_unix));
    out
}

fn title_from_file_name(file_name: &str) -> String {
    let stem = file_name
        .rsplit_once('.')
        .map(|(s, _)| s)
        .unwrap_or(file_name);
    // Buang awalan tanggal "2026-12-14_1930_" bila ada.
    let rest = match stem.split_once('_') {
        Some((head, tail))
            if head.len() == 10 && head.chars().filter(|c| *c == '-').count() == 2 =>
        {
            tail.split_once('_').map(|(_, t)| t).unwrap_or(tail)
        }
        _ => stem,
    };
    let words: Vec<String> = rest
        .split('-')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut cs = w.chars();
            match cs.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + cs.as_str(),
                None => String::new(),
            }
        })
        .collect();
    if words.is_empty() {
        stem.to_string()
    } else {
        words.join(" ")
    }
}

/// Durasi WAV PCM dari header (byte_rate + ukuran chunk data),
/// hanya membaca header chunk dan melompat (seek) melewati
/// isinya; berkas rekaman berjam-jam tidak pernah dibaca utuh
/// untuk daftar arsip. Jumlah chunk yang dijelajahi dibatasi
/// agar berkas korup tidak membuat parser berputar lama.
pub fn wav_duration_seconds(path: &Path) -> Option<f64> {
    use std::io::{Seek, SeekFrom};
    const MAX_CHUNKS: usize = 1024;
    let mut file = fs::File::open(path).ok()?;
    let total = file.metadata().ok()?.len();
    if total < 44 {
        return None;
    }
    let mut head = [0u8; 12];
    file.read_exact(&mut head).ok()?;
    if &head[0..4] != b"RIFF" || &head[8..12] != b"WAVE" {
        return None;
    }
    let mut pos = 12u64;
    let mut byte_rate: Option<u32> = None;
    for _ in 0..MAX_CHUNKS {
        if pos + 8 > total {
            return None;
        }
        file.seek(SeekFrom::Start(pos)).ok()?;
        let mut chunk_head = [0u8; 8];
        file.read_exact(&mut chunk_head).ok()?;
        let size = u32::from_le_bytes(chunk_head[4..8].try_into().ok()?) as u64;
        let body = pos + 8;
        if &chunk_head[0..4] == b"fmt " {
            // Hanya 16 byte pertama fmt yang dibutuhkan.
            if size < 16 || body + 16 > total {
                return None;
            }
            let mut fmt = [0u8; 16];
            file.read_exact(&mut fmt).ok()?;
            byte_rate = Some(u32::from_le_bytes(fmt[8..12].try_into().ok()?));
        } else if &chunk_head[0..4] == b"data" {
            let available = total.saturating_sub(body);
            // Header belum difinalisasi menulis 0 (atau ukuran
            // basi lebih besar dari berkas); pakai sisa berkas.
            let data_bytes = if size == 0 || size > available {
                available
            } else {
                size
            };
            return match byte_rate {
                Some(rate) if rate > 0 => Some(data_bytes as f64 / rate as f64),
                _ => None,
            };
        }
        // Chunk berikutnya; ukuran ganjil diberi satu byte pad.
        // Posisi wajib maju agar berkas korup tidak berputar.
        let next = body.saturating_add(size).saturating_add(size % 2);
        if next <= pos {
            return None;
        }
        pos = next;
    }
    None
}

/// Durasi rekaman dari header berkasnya, tanpa FFmpeg:
/// WAV dari chunk data, FLAC dari STREAMINFO, MP3 dari frame
/// pertama (CBR hasil Kalam akurat), M4A dari mvhd atau jumlah
/// durasi sampel fragment-nya. Semua parser hanya membaca
/// header dan melompat (seek) melewati data audio.
pub fn recording_duration_seconds(path: &Path, ext: &str) -> Option<f64> {
    match ext.to_ascii_lowercase().as_str() {
        "wav" => wav_duration_seconds(path),
        "flac" => flac_duration_seconds(path),
        "mp3" => mp3_duration_seconds(path),
        "m4a" => m4a_duration_seconds(path),
        _ => None,
    }
}

/// Baca paling banyak `max` byte dari posisi `offset` berkas.
fn read_at(path: &Path, offset: u64, max: usize) -> Option<Vec<u8>> {
    use std::io::{Seek, SeekFrom};
    let mut file = fs::File::open(path).ok()?;
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut buf = vec![0u8; max];
    let mut filled = 0;
    while filled < max {
        match file.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(_) => return None,
        }
    }
    buf.truncate(filled);
    Some(buf)
}

fn flac_duration_seconds(path: &Path) -> Option<f64> {
    // Hanya 42 byte pertama: penanda fLaC + STREAMINFO.
    let head = read_at(path, 0, 42)?;
    if head.len() < 42 || &head[0..4] != b"fLaC" {
        return None;
    }
    // Blok metadata pertama wajib STREAMINFO (tipe 0, 34 byte).
    if head[4] & 0x7f != 0 {
        return None;
    }
    let block_len = ((head[5] as usize) << 16) | ((head[6] as usize) << 8) | head[7] as usize;
    if block_len < 34 {
        return None;
    }
    let info = &head[8..42];
    let sample_rate =
        ((info[10] as u32) << 12) | ((info[11] as u32) << 4) | ((info[12] as u32) >> 4);
    let total_samples = (((info[13] & 0x0f) as u64) << 32)
        | ((info[14] as u64) << 24)
        | ((info[15] as u64) << 16)
        | ((info[16] as u64) << 8)
        | info[17] as u64;
    if sample_rate == 0 || total_samples == 0 {
        return None;
    }
    Some(total_samples as f64 / sample_rate as f64)
}

fn mp3_duration_seconds(path: &Path) -> Option<f64> {
    // Batas pindai frame pertama sesudah tag ID3; tag ID3 yang
    // besar dilompati dengan seek, tidak dibaca isinya.
    const SCAN_LIMIT: usize = 64 * 1024;
    let total = fs::metadata(path).ok()?.len();
    let mut audio_start = 0u64;
    let head10 = read_at(path, 0, 10)?;
    if head10.len() == 10 && &head10[0..3] == b"ID3" {
        let size = ((head10[6] as u64 & 0x7f) << 21)
            | ((head10[7] as u64 & 0x7f) << 14)
            | ((head10[8] as u64 & 0x7f) << 7)
            | (head10[9] as u64 & 0x7f);
        // Bit footer ID3v2.4 menambah 10 byte sesudah tag.
        let footer = if head10[5] & 0x10 != 0 { 10 } else { 0 };
        audio_start = 10 + size + footer;
        if audio_start >= total {
            return None;
        }
    }
    let head = read_at(path, audio_start, SCAN_LIMIT)?;
    let mut pos = 0usize;
    // Cari frame sync MPEG audio pertama dalam batas pindai.
    while pos + 4 <= head.len() {
        if head[pos] == 0xff && head[pos + 1] & 0xe0 == 0xe0 {
            let version = (head[pos + 1] >> 3) & 0x03; // 3=MPEG1, 2=MPEG2, 0=MPEG2.5
            let layer = (head[pos + 1] >> 1) & 0x03; // 1=Layer III
            let bitrate_idx = (head[pos + 2] >> 4) & 0x0f;
            let rate_idx = (head[pos + 2] >> 2) & 0x03;
            if layer == 1 && bitrate_idx > 0 && bitrate_idx < 15 && version != 1 && rate_idx != 3 {
                const MPEG1_L3: [u32; 15] = [
                    0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
                ];
                const MPEG2_L3: [u32; 15] =
                    [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
                let kbps = if version == 3 {
                    MPEG1_L3[bitrate_idx as usize]
                } else {
                    MPEG2_L3[bitrate_idx as usize]
                };
                let frame_at = audio_start + pos as u64;
                if kbps > 0 && total > frame_at {
                    return Some((total - frame_at) as f64 * 8.0 / (kbps as f64 * 1000.0));
                }
            }
        }
        pos += 1;
    }
    None
}

/// Satu box MP4/M4A: jenis, awal isi, akhir box (sudah dijepit
/// ke akhir induk/berkas), dan akhir yang diklaim header.
struct Mp4Box {
    kind: [u8; 4],
    body: u64,
    end: u64,
    claimed_end: u64,
}

/// Baca header box di `pos` saja (8 atau 16 byte), tanpa membaca
/// isinya. None bila header tidak masuk akal/korup.
fn read_mp4_box_header(file: &mut fs::File, pos: u64, parent_end: u64) -> Option<Mp4Box> {
    use std::io::{Seek, SeekFrom};
    if pos + 8 > parent_end {
        return None;
    }
    file.seek(SeekFrom::Start(pos)).ok()?;
    let mut head = [0u8; 16];
    file.read_exact(&mut head[..8]).ok()?;
    let size32 = u32::from_be_bytes(head[0..4].try_into().ok()?) as u64;
    let kind: [u8; 4] = head[4..8].try_into().ok()?;
    let (header_len, size) = if size32 == 1 {
        // Ukuran 64-bit (largesize) sesudah jenis box.
        file.read_exact(&mut head[8..16]).ok()?;
        (16u64, u64::from_be_bytes(head[8..16].try_into().ok()?))
    } else if size32 == 0 {
        // Box membentang sampai akhir induk (hanya sah sebagai
        // box terakhir, mis. mdat rekaman terpotong).
        (8u64, parent_end - pos)
    } else {
        (8u64, size32)
    };
    if size < header_len {
        return None;
    }
    let claimed_end = pos.checked_add(size)?;
    Some(Mp4Box {
        kind,
        body: pos + header_len,
        end: claimed_end.min(parent_end),
        claimed_end,
    })
}

/// Daftar box anak dalam rentang [start, end): hanya header
/// yang dibaca, isi box dilompati dengan seek. Jumlah box
/// dibatasi dan posisi wajib maju, jadi berkas korup dengan
/// ukuran box nol/berputar tidak menggantung parser.
fn list_mp4_boxes(file: &mut fs::File, start: u64, end: u64, max_boxes: usize) -> Vec<Mp4Box> {
    let mut out = Vec::new();
    let mut pos = start;
    for _ in 0..max_boxes {
        if pos + 8 > end {
            break;
        }
        let Some(b) = read_mp4_box_header(file, pos, end) else {
            break;
        };
        if b.claimed_end <= pos {
            break;
        }
        let next = b.claimed_end;
        out.push(b);
        if next >= end {
            break;
        }
        pos = next;
    }
    out
}

/// Baca isi box kecil (mvhd/mdhd) dengan batas keras; box yang
/// mengklaim lebih besar dari batas dianggap korup.
fn read_small_box(file: &mut fs::File, b: &Mp4Box, max: u64) -> Option<Vec<u8>> {
    use std::io::{Seek, SeekFrom};
    let len = b.end.checked_sub(b.body)?;
    if len > max {
        return None;
    }
    file.seek(SeekFrom::Start(b.body)).ok()?;
    let mut buf = vec![0u8; len as usize];
    file.read_exact(&mut buf).ok()?;
    Some(buf)
}

/// Jumlah durasi sampel dari satu trun, dibaca mengalir per
/// entri lewat buffer; jumlah entri dibatasi isi box yang
/// sebenarnya dan batas total pemanggil, jadi sample_count
/// korup yang raksasa tidak membuat parser berputar lama.
fn trun_duration_sum(file: &mut fs::File, b: &Mp4Box, budget: &mut u64) -> u64 {
    use std::io::{BufReader, Seek, SeekFrom};
    let body_len = b.end.saturating_sub(b.body);
    if body_len < 8 || *budget == 0 {
        return 0;
    }
    if file.seek(SeekFrom::Start(b.body)).is_err() {
        return 0;
    }
    let mut reader = BufReader::with_capacity(64 * 1024, file);
    let mut head = [0u8; 8];
    if reader.read_exact(&mut head).is_err() {
        return 0;
    }
    let flags = ((head[1] as u32) << 16) | ((head[2] as u32) << 8) | head[3] as u32;
    let sample_count = u32::from_be_bytes(head[4..8].try_into().unwrap()) as u64;
    let mut skip = 0u64;
    if flags & 0x000001 != 0 {
        skip += 4; // data-offset
    }
    if flags & 0x000004 != 0 {
        skip += 4; // first-sample-flags
    }
    let has_duration = flags & 0x000100 != 0;
    let entry_len = (if has_duration { 4 } else { 0 })
        + (if flags & 0x000200 != 0 { 4 } else { 0 })
        + (if flags & 0x000400 != 0 { 4 } else { 0 })
        + (if flags & 0x000800 != 0 { 4 } else { 0 });
    if !has_duration || entry_len == 0 {
        return 0;
    }
    let entries_fit = body_len.saturating_sub(8 + skip) / entry_len as u64;
    let entries = sample_count.min(entries_fit).min(*budget);
    if skip > 0 && reader.seek(SeekFrom::Current(skip as i64)).is_err() {
        return 0;
    }
    let mut total: u64 = 0;
    let mut entry = [0u8; 16];
    for _ in 0..entries {
        if reader.read_exact(&mut entry[..entry_len as usize]).is_err() {
            break;
        }
        total = total.saturating_add(u32::from_be_bytes(entry[0..4].try_into().unwrap()) as u64);
        *budget -= 1;
    }
    total
}

/// Durasi M4A/MP4: mvhd bila terisi (berkas biasa), selain itu
/// jumlah durasi sampel di semua trun fragment dibagi timescale
/// mdhd trek audio (berkas terfragmentasi hasil Kalam). Hanya
/// header box dan box kecil yang dibaca; mdat raksasa dilompati
/// dengan seek, dan semua perulangan dibatasi agar berkas korup
/// tidak menggantung daftar arsip.
fn m4a_duration_seconds(path: &Path) -> Option<f64> {
    // Rekaman terfragmentasi berjam-jam: fragment sekitar satu
    // detik, jadi box tingkat atasnya puluhan ribu; batas ini
    // jauh di atasnya tetapi tetap menghentikan berkas korup.
    const MAX_TOP_BOXES: usize = 200_000;
    const MAX_CHILD_BOXES: usize = 10_000;
    // Batas total entri trun yang dijumlahkan (AAC 48 kHz
    // sekitar 47 frame/detik; 5 juta entri > 24 jam).
    const MAX_TRUN_ENTRIES: u64 = 5_000_000;
    let mut file = fs::File::open(path).ok()?;
    let total = file.metadata().ok()?.len();
    if total < 8 {
        return None;
    }
    let top = list_mp4_boxes(&mut file, 0, total, MAX_TOP_BOXES);
    let moov = top.iter().find(|b| &b.kind == b"moov")?;
    let moov_children = list_mp4_boxes(&mut file, moov.body, moov.end, MAX_CHILD_BOXES);
    if let Some(mvhd) = moov_children.iter().find(|b| &b.kind == b"mvhd") {
        if let Some(body) = read_small_box(&mut file, mvhd, 256) {
            if !body.is_empty() {
                let (timescale, duration) = if body[0] == 1 && body.len() >= 32 {
                    (
                        u32::from_be_bytes(body[20..24].try_into().ok()?) as u64,
                        u64::from_be_bytes(body[24..32].try_into().ok()?),
                    )
                } else if body.len() >= 20 {
                    (
                        u32::from_be_bytes(body[12..16].try_into().ok()?) as u64,
                        u32::from_be_bytes(body[16..20].try_into().ok()?) as u64,
                    )
                } else {
                    (0, 0)
                };
                if timescale > 0 && duration > 0 {
                    return Some(duration as f64 / timescale as f64);
                }
            }
        }
    }
    // Terfragmentasi: timescale dari mdhd trek pertama.
    let mut timescale: Option<u64> = None;
    for trak in moov_children.iter().filter(|b| &b.kind == b"trak") {
        let trak_children = list_mp4_boxes(&mut file, trak.body, trak.end, MAX_CHILD_BOXES);
        if let Some(mdia) = trak_children.iter().find(|b| &b.kind == b"mdia") {
            let mdia_children = list_mp4_boxes(&mut file, mdia.body, mdia.end, MAX_CHILD_BOXES);
            if let Some(mdhd) = mdia_children.iter().find(|b| &b.kind == b"mdhd") {
                if let Some(body) = read_small_box(&mut file, mdhd, 256) {
                    if !body.is_empty() {
                        timescale = if body[0] == 1 && body.len() >= 24 {
                            Some(u32::from_be_bytes(body[20..24].try_into().ok()?) as u64)
                        } else if body.len() >= 16 {
                            Some(u32::from_be_bytes(body[12..16].try_into().ok()?) as u64)
                        } else {
                            None
                        };
                    }
                }
            }
        }
        if timescale.is_some() {
            break;
        }
    }
    let timescale = timescale.filter(|t| *t > 0)?;
    let mut budget = MAX_TRUN_ENTRIES;
    let mut total_samples: u64 = 0;
    for moof in top.iter().filter(|b| &b.kind == b"moof") {
        if budget == 0 {
            break;
        }
        for traf in list_mp4_boxes(&mut file, moof.body, moof.end, MAX_CHILD_BOXES)
            .iter()
            .filter(|b| &b.kind == b"traf")
        {
            for trun in list_mp4_boxes(&mut file, traf.body, traf.end, MAX_CHILD_BOXES)
                .iter()
                .filter(|b| &b.kind == b"trun")
            {
                total_samples =
                    total_samples.saturating_add(trun_duration_sum(&mut file, trun, &mut budget));
            }
        }
    }
    if total_samples == 0 {
        return None;
    }
    Some(total_samples as f64 / timescale as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("siarkajian-appcore-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn slug_judul_aman() {
        assert_eq!(
            slugify("Keutamaan Kalimat yang Baik!"),
            "keutamaan-kalimat-yang-baik"
        );
        assert_eq!(slugify("  Kajian  Ahad  Pagi "), "kajian-ahad-pagi");
        assert_eq!(slugify("!!!"), "kajian");
        assert_eq!(slugify(""), "kajian");
    }

    #[test]
    fn migrasi_folder_rekaman_nama_lama() {
        let documents = temp_dir("migrasi");
        let lama = documents.join("SiarKajian").join("rekaman");
        fs::create_dir_all(&lama).unwrap();
        fs::write(lama.join("kajian.wav"), b"RIFF").unwrap();
        let hasil = recordings_dir_in_documents(&documents);
        assert_eq!(hasil, documents.join("Kalam").join("rekaman"));
        assert!(hasil.join("kajian.wav").exists());
        assert!(!documents.join("SiarKajian").exists());
        let _ = fs::remove_dir_all(&documents);
    }

    #[test]
    fn daftar_rekaman_dan_durasi_wav() {
        let dir = temp_dir("list");
        let mut w =
            WavWriter16::create(dir.join("2026-12-14_1930_kajian-ahad.wav"), 48000, 1).unwrap();
        w.write_f32(&vec![0.1f32; 48000]).unwrap(); // 1 detik
        w.finalize().unwrap();
        fs::write(dir.join("catatan.txt"), b"bukan rekaman").unwrap();
        fs::write(dir.join("lama.mp3"), b"ID3").unwrap();
        fs::write(dir.join("kajian.m4a"), b"\0\0\0\x18ftypM4A ").unwrap();
        fs::write(dir.join("arsip.flac"), b"fLaC").unwrap();

        let list = list_recordings(&dir);
        assert_eq!(list.len(), 4);
        for kind in ["WAV", "MP3", "M4A", "FLAC"] {
            assert!(list.iter().any(|r| r.kind == kind), "kind {kind} hilang");
        }
        let wav = list.iter().find(|r| r.kind == "WAV").unwrap();
        assert_eq!(wav.title, "Kajian Ahad");
        assert!((wav.duration_seconds.unwrap() - 1.0).abs() < 0.01);
        assert_eq!(wav.size_bytes, 44 + 96000);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn folder_rekaman_custom_divalidasi_jujur() {
        let dir = temp_dir("custom-ok");
        assert!(validate_recordings_dir(&dir).is_ok());
        // Berkas uji tulis tidak tertinggal.
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        assert_eq!(recordings_dir_problem(&dir), None);

        let hilang = dir.join("sudah-dihapus");
        let err = validate_recordings_dir(&hilang).unwrap_err();
        assert!(err.contains("tidak ditemukan"), "{err}");
        assert!(err.contains("tidak dimulai ke folder lain"), "{err}");
        assert_eq!(recordings_dir_problem(&hilang), Some("missing"));
        // Folder hilang tidak dibuat diam-diam saat mulai rekam.
        let err = start_recording_file(
            &hilang,
            true,
            RecordingFormat::Wav,
            None,
            "Kajian",
            "Ust. X",
            48000,
            1,
        )
        .err()
        .unwrap();
        assert!(err.contains("tidak ditemukan"), "{err}");
        assert!(!hilang.exists());

        let berkas = dir.join("bukan-folder.txt");
        fs::write(&berkas, b"x").unwrap();
        let err = validate_recordings_dir(&berkas).unwrap_err();
        assert!(err.contains("bukan folder"), "{err}");
        assert_eq!(recordings_dir_problem(&berkas), Some("not_directory"));

        // Folder bawaan tetap dibuat otomatis bila belum ada.
        let bawaan = dir.join("baru").join("rekaman");
        let rec = start_recording_file(
            &bawaan,
            false,
            RecordingFormat::Wav,
            None,
            "Kajian",
            "Ust. X",
            48000,
            1,
        )
        .unwrap();
        finalize_recording(rec, 0).unwrap();
        assert!(bawaan.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn folder_efektif_mengikuti_pilihan_operator() {
        let (dir, custom) = effective_recordings_dir(Some("  D:\\Arsip Kajian  "));
        assert_eq!(dir, PathBuf::from("D:\\Arsip Kajian"));
        assert!(custom);
        let (_, custom) = effective_recordings_dir(None);
        assert!(!custom);
        let (_, custom) = effective_recordings_dir(Some("   "));
        assert!(!custom);
    }

    #[test]
    fn format_bawaan_m4a_dan_perkiraan_ukuran_jujur() {
        assert_eq!(RecordingFormat::default(), RecordingFormat::M4a);
        assert!(RecordingFormat::M4a.needs_ffmpeg());
        assert!(!RecordingFormat::Wav.needs_ffmpeg());
        // 128 kbps = 57,6 MB per jam.
        assert_eq!(
            RecordingFormat::M4a.approx_bytes_per_hour(48000, 2),
            57_600_000
        );
        assert_eq!(
            RecordingFormat::Mp3.approx_bytes_per_hour(48000, 2),
            57_600_000
        );
        // WAV 48 kHz stereo = 691,2 MB per jam; FLAC kira-kira 45%.
        assert_eq!(
            RecordingFormat::Wav.approx_bytes_per_hour(48000, 2),
            691_200_000
        );
        assert_eq!(
            RecordingFormat::Flac.approx_bytes_per_hour(48000, 2),
            311_040_000
        );
    }

    #[test]
    fn format_terkompresi_tanpa_ffmpeg_ditolak_jujur_wav_jalan() {
        let dir = temp_dir("tanpa-ffmpeg-format");
        for format in [
            RecordingFormat::M4a,
            RecordingFormat::Mp3,
            RecordingFormat::Flac,
        ] {
            let err = start_recording_file(&dir, false, format, None, "Kajian", "Ust. X", 48000, 2)
                .err()
                .unwrap();
            assert!(err.contains("membutuhkan FFmpeg"), "{err}");
            assert!(err.contains("WAV"), "{err}");
            assert!(err.contains("tidak dimulai"), "{err}");
        }
        // Tidak ada berkas setengah jadi yang tertinggal.
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        let rec = start_recording_file(
            &dir,
            false,
            RecordingFormat::Wav,
            None,
            "Kajian",
            "Ust. X",
            48000,
            2,
        )
        .unwrap();
        finalize_recording(rec, 0).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rekaman_semua_format_tertulis_dan_durasi_terbaca() {
        let Some(ffmpeg) = crate::broadcast::find_ffmpeg() else {
            return; // lingkungan uji tanpa FFmpeg: jalur jujur diuji di atas
        };
        let dir = temp_dir("semua-format");
        for format in [
            RecordingFormat::M4a,
            RecordingFormat::Mp3,
            RecordingFormat::Flac,
            RecordingFormat::Wav,
        ] {
            let mut rec = start_recording_file(
                &dir,
                false,
                format,
                Some(&ffmpeg),
                "Kajian Format",
                "Ust. Contoh",
                48000,
                2,
            )
            .unwrap();
            assert!(rec.file_name.ends_with(&format!(".{}", format.extension())));
            assert_eq!(rec.status(0).format, format.label());
            // 2 detik nada 440 Hz stereo.
            let mut samples = Vec::with_capacity(48000 * 2 * 2);
            for i in 0..48000 * 2 {
                let v = 0.3 * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 48000.0).sin();
                samples.push(v);
                samples.push(v);
            }
            rec.writer.write_f32(&samples).unwrap();
            let summary = finalize_recording(rec, 0).unwrap();
            assert!((summary.duration_seconds - 2.0).abs() < 0.05);
            assert!(summary.size_bytes > 5_000, "{} kosong", format.label());
            if format == RecordingFormat::M4a || format == RecordingFormat::Mp3 {
                // 128 kbps: 2 detik kira-kira 32 KB, jauh di bawah WAV.
                assert!(
                    summary.size_bytes < 60_000,
                    "{} {}",
                    format.label(),
                    summary.size_bytes
                );
            }
            let durasi =
                recording_duration_seconds(&dir.join(&summary.file_name), format.extension())
                    .unwrap_or_else(|| panic!("durasi {} tidak terbaca", format.label()));
            assert!(
                (durasi - 2.0).abs() < 0.25,
                "durasi {} = {durasi}",
                format.label()
            );
        }
        let list = list_recordings(&dir);
        assert_eq!(list.len(), 4);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn keputusan_ruang_disk_jujur() {
        // Terlalu sempit: ditolak sebelum mulai.
        let err =
            disk_space_verdict(Some(10 * 1024 * 1024), RecordingFormat::M4a, 48000, 2).unwrap_err();
        assert!(err.contains("Ruang disk"), "{err}");
        assert!(err.contains("tidak dimulai"), "{err}");
        // Cukup memulai tetapi tidak sampai sejam WAV: peringatan.
        let warning = disk_space_verdict(Some(100 * 1024 * 1024), RecordingFormat::Wav, 48000, 2)
            .unwrap()
            .expect("peringatan disk menipis");
        assert!(warning.contains("menit"), "{warning}");
        // Lega untuk M4A sejam: tanpa peringatan.
        assert!(
            disk_space_verdict(Some(500 * 1024 * 1024), RecordingFormat::M4a, 48000, 2)
                .unwrap()
                .is_none()
        );
        // Tidak diketahui: tidak mengarang, tidak memblokir.
        assert!(disk_space_verdict(None, RecordingFormat::Wav, 48000, 2)
            .unwrap()
            .is_none());
    }

    #[test]
    fn ruang_bebas_disk_terbaca() {
        let dir = temp_dir("disk-bebas");
        let free = disk_free_bytes(&dir).expect("ruang bebas folder uji terbaca");
        assert!(free > 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(not(windows))]
    #[test]
    fn parse_df_kolom_tersedia() {
        let text = "Filesystem     1024-blocks    Used Available Capacity Mounted on\n/dev/sda1        100000000 40000000  60000000      40% /home/user/My Disk\n";
        assert_eq!(parse_df_available_bytes(text), Some(60_000_000 * 1024));
        assert_eq!(parse_df_available_bytes("bukan df"), None);
    }

    #[test]
    fn durasi_arsip_berkas_besar_sparse_header_saja() {
        use std::io::{Seek, SeekFrom};
        let dir = temp_dir("sparse");

        // WAV sparse 200 MB: durasi dari header, isi tidak dibaca.
        let wav = dir.join("besar.wav");
        {
            let mut w = WavWriter16::create(&wav, 48000, 2).unwrap();
            w.write_f32(&vec![0.1f32; 48000 * 2]).unwrap();
            w.finalize().unwrap();
            let f = fs::OpenOptions::new().write(true).open(&wav).unwrap();
            f.set_len(200 * 1024 * 1024).unwrap();
        }
        // Header menyebut 1 detik walau berkasnya 200 MB.
        let d = wav_duration_seconds(&wav).unwrap();
        assert!((d - 1.0).abs() < 0.01, "{d}");

        // FLAC sparse: STREAMINFO saja yang dibaca.
        let flac = dir.join("besar.flac");
        {
            let mut head = vec![0u8; 42];
            head[0..4].copy_from_slice(b"fLaC");
            head[4] = 0x80; // blok terakhir, tipe STREAMINFO
            head[7] = 34;
            let rate = 48000u32;
            let total = 48000u64 * 3600;
            head[18] = (rate >> 12) as u8;
            head[19] = (rate >> 4) as u8;
            head[20] = ((rate & 0xf) << 4) as u8;
            head[21] = ((total >> 32) & 0xf) as u8;
            head[22] = (total >> 24) as u8;
            head[23] = (total >> 16) as u8;
            head[24] = (total >> 8) as u8;
            head[25] = total as u8;
            fs::write(&flac, &head).unwrap();
            let f = fs::OpenOptions::new().write(true).open(&flac).unwrap();
            f.set_len(100 * 1024 * 1024).unwrap();
        }
        let d = recording_duration_seconds(&flac, "flac").unwrap();
        assert!((d - 3600.0).abs() < 0.01, "{d}");

        // MP3 dengan tag ID3 200 KB dilompati seek, frame sparse.
        let mp3 = dir.join("tag-besar.mp3");
        {
            let tag_size = 200_000u64;
            let mut f = fs::File::create(&mp3).unwrap();
            let mut id3 = [0u8; 10];
            id3[0..3].copy_from_slice(b"ID3");
            id3[3] = 3;
            id3[6] = ((tag_size >> 21) & 0x7f) as u8;
            id3[7] = ((tag_size >> 14) & 0x7f) as u8;
            id3[8] = ((tag_size >> 7) & 0x7f) as u8;
            id3[9] = (tag_size & 0x7f) as u8;
            f.write_all(&id3).unwrap();
            f.seek(SeekFrom::Start(10 + tag_size)).unwrap();
            // Frame MPEG1 Layer III 128 kbps.
            f.write_all(&[0xff, 0xfb, 0x90, 0x00]).unwrap();
            f.set_len(10 + tag_size + 128_000).unwrap();
        }
        let d = recording_duration_seconds(&mp3, "mp3").unwrap();
        assert!((d - 8.0).abs() < 0.01, "{d}");

        // M4A: mdat raksasa sparse dilompati seek ke moov/mvhd.
        let m4a = dir.join("besar.m4a");
        {
            fn mp4_box(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
                let mut out = Vec::new();
                out.extend_from_slice(&((8 + body.len()) as u32).to_be_bytes());
                out.extend_from_slice(kind);
                out.extend_from_slice(body);
                out
            }
            let mut mvhd = vec![0u8; 100];
            mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes()); // timescale
            mvhd[16..20].copy_from_slice(&3_600_000u32.to_be_bytes()); // 1 jam
            let moov = mp4_box(b"moov", &mp4_box(b"mvhd", &mvhd));
            let ftyp = mp4_box(b"ftyp", b"M4A \0\0\0\0M4A ");
            let mut f = fs::File::create(&m4a).unwrap();
            f.write_all(&ftyp).unwrap();
            // mdat largesize 100 MB, isinya sparse.
            let mdat_size = 100u64 * 1024 * 1024;
            f.write_all(&1u32.to_be_bytes()).unwrap();
            f.write_all(b"mdat").unwrap();
            f.write_all(&mdat_size.to_be_bytes()).unwrap();
            f.seek(SeekFrom::Start(ftyp.len() as u64 + mdat_size))
                .unwrap();
            f.write_all(&moov).unwrap();
        }
        let d = recording_duration_seconds(&m4a, "m4a").unwrap();
        assert!((d - 3600.0).abs() < 0.01, "{d}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parser_m4a_korup_tidak_menggantung() {
        let dir = temp_dir("m4a-korup");
        fn mp4_box(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
            let mut out = Vec::new();
            out.extend_from_slice(&((8 + body.len()) as u32).to_be_bytes());
            out.extend_from_slice(kind);
            out.extend_from_slice(body);
            out
        }
        // Ukuran box lebih kecil dari headernya.
        let p1 = dir.join("kecil.m4a");
        fs::write(&p1, [0, 0, 0, 4, b'm', b'o', b'o', b'v']).unwrap();
        assert_eq!(recording_duration_seconds(&p1, "m4a"), None);
        // Ukuran box raksasa melampaui berkas.
        let p2 = dir.join("raksasa.m4a");
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&u32::MAX.to_be_bytes());
        bytes.extend_from_slice(b"moov");
        bytes.extend_from_slice(&[0u8; 32]);
        fs::write(&p2, &bytes).unwrap();
        assert_eq!(recording_duration_seconds(&p2, "m4a"), None);
        // trun dengan sample_count raksasa tetapi box kecil:
        // hanya entri yang muat dijumlahkan, parser berhenti.
        let mut mdhd = vec![0u8; 32];
        mdhd[12..16].copy_from_slice(&48000u32.to_be_bytes());
        let moov = mp4_box(
            b"moov",
            &mp4_box(b"trak", &mp4_box(b"mdia", &mp4_box(b"mdhd", &mdhd))),
        );
        let mut trun = vec![0u8; 8 + 4 * 4];
        trun[2] = 0x01; // flags: sample-duration-present (0x000100)
        trun[4..8].copy_from_slice(&u32::MAX.to_be_bytes());
        for i in 0..4 {
            trun[8 + i * 4..12 + i * 4].copy_from_slice(&48000u32.to_be_bytes());
        }
        let moof = mp4_box(b"moof", &mp4_box(b"traf", &mp4_box(b"trun", &trun)));
        let p3 = dir.join("trun-korup.m4a");
        fs::write(&p3, [moov, moof].concat()).unwrap();
        // 4 entri x 48000 / timescale 48000 = 4 detik.
        let d = recording_duration_seconds(&p3, "m4a").unwrap();
        assert!((d - 4.0).abs() < 0.01, "{d}");
        // WAV dengan chunk berukuran nol berulang: dibatasi.
        let p4 = dir.join("chunk-nol.wav");
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&0u32.to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        for _ in 0..5000 {
            wav.extend_from_slice(b"junk");
            wav.extend_from_slice(&0u32.to_le_bytes());
        }
        fs::write(&p4, &wav).unwrap();
        assert_eq!(wav_duration_seconds(&p4), None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn penanda_sesi_tersimpan_sejak_mulai_dan_saat_berhenti() {
        let dir = temp_dir("penanda-sesi");
        let mut rec = start_recording_file(
            &dir,
            false,
            RecordingFormat::Wav,
            None,
            "Kajian Penanda",
            "Ust. Contoh",
            48000,
            1,
        )
        .unwrap();
        // Penanda ada sejak awal dengan tanggal lokal hari ini.
        let meta = editor::read_meta(&rec.path);
        assert_eq!(meta.title, "Kajian Penanda");
        assert_eq!(meta.speaker, "Ust. Contoh");
        assert_eq!(
            meta.date,
            chrono::Local::now().format("%Y-%m-%d").to_string()
        );
        rec.writer.write_f32(&vec![0.1f32; 48000]).unwrap();
        // Penanda bab operator selama rekaman tidak ditimpa
        // pembaruan penanda sesi saat berhenti.
        editor::save_meta(
            &dir,
            &rec.file_name.clone(),
            &editor::RecordingMeta {
                title: "Kajian Penanda".to_string(),
                speaker: "Ust. Contoh".to_string(),
                date: meta.date.clone(),
                chapters: vec![editor::ChapterMark {
                    seconds: 0.5,
                    label: "Pembuka".to_string(),
                }],
                duration_seconds: 0.0,
            },
        )
        .unwrap();
        let summary = finalize_recording(rec, 0).unwrap();
        assert!(summary.warning.is_none(), "{:?}", summary.warning);
        let meta = editor::read_meta(&dir.join(&summary.file_name));
        assert!((meta.duration_seconds - 1.0).abs() < 0.01);
        assert_eq!(meta.chapters.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn penanda_bab_sesi_tersimpan_selama_rekaman_berjalan() {
        // Crash di tengah kajian tidak boleh menghilangkan
        // penanda bab: penanda dari UI masuk penanda pendamping
        // saat itu juga, bukan menunggu tombol Berhenti.
        let dir = temp_dir("penanda-bab-sesi");
        let mut rec = start_recording_file(
            &dir,
            false,
            RecordingFormat::Wav,
            None,
            "Kajian Bab",
            "Ust. Contoh",
            48000,
            1,
        )
        .unwrap();
        rec.writer.write_f32(&vec![0.1f32; 48000 * 2]).unwrap();
        rec.title = "Kajian Bab Diperbarui".to_string();
        rec.chapters = vec![
            editor::ChapterMark {
                seconds: 0.5,
                label: "Bab 1".to_string(),
            },
            editor::ChapterMark {
                seconds: 1.5,
                label: "Bab 2".to_string(),
            },
        ];
        write_session_meta(&rec).unwrap();
        let meta = editor::read_meta(&rec.path);
        assert_eq!(meta.title, "Kajian Bab Diperbarui");
        assert_eq!(meta.chapters.len(), 2);
        assert_eq!(meta.chapters[1].label, "Bab 2");
        assert!((meta.duration_seconds - 2.0).abs() < 0.01);
        // Estimasi sisa disk tampil dari ruang bebas terakhir.
        let status = rec.status(0);
        if status.disk_free_bytes.is_some() {
            assert!(status.disk_estimated_minutes.unwrap_or(0.0) > 0.0);
        }
        let _ = finalize_recording(rec, 0).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    fn fake_ffmpeg_script(dir: &Path, name: &str, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[cfg(unix)]
    #[test]
    fn ffmpeg_mati_saat_mulai_ditolak_dan_tidak_meninggalkan_berkas() {
        let dir = temp_dir("ffmpeg-mati-mulai");
        let err = start_recording_file(
            &dir,
            false,
            RecordingFormat::Mp3,
            Some(Path::new("/bin/false")),
            "Kajian",
            "Ust. X",
            48000,
            2,
        )
        .err()
        .unwrap();
        assert!(err.contains("berhenti di tengah"), "{err}");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn kegagalan_rekaman_membersihkan_keadaan_dan_bisa_mulai_lagi() {
        let dir = temp_dir("gagal-bersih");
        let status = Arc::new(Mutex::new(EngineStatus::default()));
        // Rekaman yang encodernya mati di tengah jalan.
        let mut rec = start_recording_file(
            &dir,
            false,
            RecordingFormat::Wav,
            None,
            "Kajian Gagal",
            "Ust. X",
            48000,
            1,
        )
        .unwrap();
        let script = fake_ffmpeg_script(
            &dir,
            "ffmpeg-mati-tengah",
            "sleep 0.3; echo 'disk penuh pura-pura' >&2; exit 3",
        );
        rec.writer = RecordingWriter::Ffmpeg(
            FfmpegWriter::spawn(
                &script,
                RecordingFormat::Mp3,
                &dir.join("parsial.mp3"),
                48000,
                1,
                "Kajian Gagal",
                "Ust. X",
            )
            .unwrap(),
        );
        let mut recording = Some(rec);
        std::thread::sleep(Duration::from_millis(600));
        let health = recording
            .as_mut()
            .unwrap()
            .writer
            .check_health()
            .unwrap_err();
        assert!(health.contains("berhenti di tengah"), "{health}");
        // Penulisan berikutnya juga galat jujur, bukan Ok diam-diam.
        assert!(recording
            .as_mut()
            .unwrap()
            .writer
            .write_f32(&[0.1, 0.2])
            .is_err());
        let message = fail_active_recording(&mut recording, &status, 0, health);
        assert!(message.contains("berhenti di tengah"), "{message}");
        assert!(recording.is_none(), "keadaan harus bersih");
        {
            let s = status.lock().unwrap();
            assert!(s.recording.is_none(), "UI harus terbuka kuncinya");
            assert!(s.recording_error.is_some());
            assert!(s.error.is_some());
        }
        // Bisa mulai lagi sesudah kegagalan.
        let rec2 = start_recording_file(
            &dir,
            false,
            RecordingFormat::Wav,
            None,
            "Kajian Berikutnya",
            "Ust. X",
            48000,
            1,
        )
        .unwrap();
        recording = Some(rec2);
        let summary = stop_active_recording(&mut recording, &status, 0).unwrap();
        assert!(summary.file_name.ends_with(".wav"));
        assert!(recording.is_none());
        assert!(status.lock().unwrap().recording.is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn stop_gagal_tetap_membersihkan_keadaan() {
        let dir = temp_dir("stop-gagal");
        let status = Arc::new(Mutex::new(EngineStatus::default()));
        let mut rec = start_recording_file(
            &dir,
            false,
            RecordingFormat::Wav,
            None,
            "Kajian Stop",
            "Ust. X",
            48000,
            1,
        )
        .unwrap();
        let script = fake_ffmpeg_script(&dir, "ffmpeg-stop-gagal", "sleep 0.3; exit 5");
        rec.writer = RecordingWriter::Ffmpeg(
            FfmpegWriter::spawn(
                &script,
                RecordingFormat::Mp3,
                &dir.join("parsial2.mp3"),
                48000,
                1,
                "Kajian Stop",
                "Ust. X",
            )
            .unwrap(),
        );
        let mut recording = Some(rec);
        std::thread::sleep(Duration::from_millis(600));
        let err = stop_active_recording(&mut recording, &status, 0).unwrap_err();
        assert!(!err.is_empty());
        assert!(recording.is_none(), "stop gagal tetap membersihkan");
        let s = status.lock().unwrap();
        assert!(s.recording.is_none());
        assert!(s.recording_error.is_some());
        drop(s);
        // Dan rekaman berikutnya bisa dimulai.
        assert!(start_recording_file(
            &dir,
            false,
            RecordingFormat::Wav,
            None,
            "Kajian Lagi",
            "Ust. X",
            48000,
            1,
        )
        .is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn berkas_rekaman_dari_judul_tidak_menimpa() {
        let dir = temp_dir("name");
        let a = start_recording_file(
            &dir,
            false,
            RecordingFormat::Wav,
            None,
            "Kajian Ahad",
            "Ust. X",
            48000,
            1,
        )
        .unwrap();
        let name_a = a.file_name.clone();
        finalize_recording(a, 0).unwrap();
        let b = start_recording_file(
            &dir,
            false,
            RecordingFormat::Wav,
            None,
            "Kajian Ahad",
            "Ust. X",
            48000,
            1,
        )
        .unwrap();
        assert_ne!(name_a, b.file_name);
        assert!(name_a.ends_with("_kajian-ahad.wav"));
        finalize_recording(b, 0).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn loudness_perkiraan_bergerbang_hening() {
        let mut acc = LoudnessAccumulator::default();
        assert_eq!(acc.approx_lufs(), None);
        // Hening di bawah gerbang tidak masuk hitungan.
        acc.add_chunk(0.001, 48000);
        assert_eq!(acc.approx_lufs(), None);
        // RMS tetap 0,1 (-20 dBFS) satu detik stereo 48 kHz:
        // perkiraan -20 - 0,691 = -20,69 LUFS.
        acc.add_chunk(0.1, 96000);
        let lufs = acc.approx_lufs().unwrap();
        assert!((lufs - (-20.691)).abs() < 0.01, "{lufs}");
        assert!((acc.gated_seconds(48000, 2) - 1.0).abs() < 0.001);
        // Jeda hening sesudahnya tidak mengencerkan nilai.
        acc.add_chunk(0.0, 96000 * 10);
        assert!((acc.approx_lufs().unwrap() - lufs).abs() < 0.001);
        acc.reset();
        assert_eq!(acc.approx_lufs(), None);
    }
}
