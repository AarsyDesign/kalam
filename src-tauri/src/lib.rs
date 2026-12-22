//! Lapisan Tauri Kalam.
//!
//! Perintah UI: perangkat mic, monitor level, rekam lokal
//! M4A/MP3/FLAC/WAV,
//! daftar rekaman, tujuan siaran generik (Icecast/RTMP bernama
//! bebas, Shoutcast DNAS 1 dan 2, struktur SRT disiapkan), poster RTMP, status
//! FFmpeg pendamping, dan pemeriksa update. Rahasia tujuan diisi
//! operator di aplikasi dan disimpan brankas kredensial sistem;
//! tidak pernah dikembalikan ke UI.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path};
use std::sync::Mutex;

use app_core::broadcast::{
    check_update, ffmpeg_status, find_ffmpeg, install_ffmpeg, poster_preview, save_poster,
    AudioHub, BranchRuntime, BroadcastManager, Destination, FfmpegInstallResult, FfmpegStatus,
    Protocol, UpdateCheck,
};
use app_core::editor::{ChapterMark, EditRequest, EditResult, EditorInfo, RecordingMeta};
use app_core::readiness::{
    evaluate_readiness, probe_internet, readiness_summary, test_destination, DestinationFact,
    DestinationTest, ReadinessContext, ReadinessItem,
};
use app_core::transcript::{
    download_transcript_pack, export_note_txt, load_note, remove_transcript_pack, save_note,
    transcribe_recording, transcript_status, NoteView, TranscriptResult, TranscriptStatus,
};
use app_core::{
    default_recordings_dir, disk_free_bytes, effective_recordings_dir, list_input_devices,
    list_recordings, recordings_dir_problem, validate_recordings_dir, Engine, EngineStatus,
    LevelEvent, RecordingFile, RecordingFormat, RecordingStatus, RecordingSummary,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

/// Pencegah sleep Windows selama rekam/siaran berjalan.
/// `SetThreadExecutionState` berlaku per thread, jadi satu
/// thread khusus memegang keadaan bangun selama sesi aktif
/// dan melepasnya saat sesi selesai. Di luar Windows tidak
/// melakukan apa-apa selain mencatat keadaan.
struct SleepGuard {
    tx: std::sync::mpsc::Sender<bool>,
    active: std::sync::atomic::AtomicBool,
}

impl SleepGuard {
    fn new() -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<bool>();
        std::thread::spawn(move || {
            #[cfg(windows)]
            {
                const ES_CONTINUOUS: u32 = 0x8000_0000;
                const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
                const ES_AWAYMODE_REQUIRED: u32 = 0x0000_0040;
                extern "system" {
                    fn SetThreadExecutionState(es_flags: u32) -> u32;
                }
                while let Ok(on) = rx.recv() {
                    let flags = if on {
                        ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_AWAYMODE_REQUIRED
                    } else {
                        ES_CONTINUOUS
                    };
                    unsafe {
                        SetThreadExecutionState(flags);
                    }
                }
                unsafe {
                    SetThreadExecutionState(ES_CONTINUOUS);
                }
            }
            #[cfg(not(windows))]
            {
                while rx.recv().is_ok() {}
            }
        });
        Self {
            tx,
            active: std::sync::atomic::AtomicBool::new(false),
        }
    }

    fn set(&self, on: bool) {
        use std::sync::atomic::Ordering;
        if self.active.swap(on, Ordering::SeqCst) != on {
            let _ = self.tx.send(on);
        }
    }
}

struct AppState {
    engine: Mutex<Option<Engine>>,
    hub: AudioHub,
    broadcast: BroadcastManager,
    sleep_guard: SleepGuard,
    /// Operator sudah mengonfirmasi tutup saat sesi berjalan.
    allow_close: std::sync::atomic::AtomicBool,
    ffmpeg_installing: std::sync::atomic::AtomicBool,
    transcript_cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    transcript_busy: std::sync::atomic::AtomicBool,
}

impl Default for AppState {
    fn default() -> Self {
        let hub = AudioHub::new();
        Self {
            engine: Mutex::new(None),
            broadcast: BroadcastManager::open_default(hub.clone()),
            hub,
            sleep_guard: SleepGuard::new(),
            allow_close: std::sync::atomic::AtomicBool::new(false),
            ffmpeg_installing: std::sync::atomic::AtomicBool::new(false),
            transcript_cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            transcript_busy: std::sync::atomic::AtomicBool::new(false),
        }
    }
}

#[derive(Serialize)]
struct DeviceDto {
    index: usize,
    name: String,
    is_default: bool,
    default_format: Option<String>,
}

#[derive(Serialize)]
struct DestinationView {
    #[serde(flatten)]
    destination: Destination,
    has_secret: bool,
    running: bool,
}

#[derive(Serialize)]
struct SettingsView {
    recordings_dir: String,
    recordings_dir_custom: bool,
    recordings_dir_default: String,
    /// "missing" / "not_directory" bila folder pilihan operator
    /// bermasalah, agar UI menampilkannya jujur.
    recordings_dir_problem: Option<String>,
    /// Format rekaman lokal terpilih: "m4a" | "mp3" | "flac" | "wav".
    recording_format: RecordingFormat,
    destinations: Vec<DestinationView>,
    statuses: Vec<BranchRuntime>,
    ffmpeg: FfmpegStatus,
    app_version: String,
}

/// Folder rekaman yang sedang dipakai beserta penanda pilihan
/// operator, dari pengaturan tersimpan.
fn recordings_choice(state: &AppState) -> (std::path::PathBuf, bool) {
    let settings = state.broadcast.store.settings();
    effective_recordings_dir(settings.recordings_dir.as_deref())
}

fn settings_view(state: &AppState) -> SettingsView {
    let settings = state.broadcast.store.settings();
    let (recordings_dir, recordings_dir_custom) =
        effective_recordings_dir(settings.recordings_dir.as_deref());
    SettingsView {
        recordings_dir_problem: if recordings_dir_custom {
            recordings_dir_problem(&recordings_dir).map(str::to_string)
        } else {
            None
        },
        recordings_dir: recordings_dir.to_string_lossy().into_owned(),
        recordings_dir_custom,
        recording_format: settings.recording_format,
        recordings_dir_default: default_recordings_dir().to_string_lossy().into_owned(),
        destinations: settings
            .destinations
            .into_iter()
            .map(|destination| DestinationView {
                has_secret: state.broadcast.store.has_secret(&destination.id),
                running: state.broadcast.is_running(&destination.id),
                destination,
            })
            .collect(),
        statuses: state.broadcast.statuses(),
        ffmpeg: ffmpeg_status(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
    }
}

/// Keadaan sesi untuk pencegah sleep dan konfirmasi tutup:
/// (rekaman berjalan, jumlah tujuan siaran aktif).
fn session_activity(state: &AppState) -> (bool, usize) {
    let recording = state
        .engine
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|e| e.status().recording.is_some()))
        .unwrap_or(false);
    let broadcasting = state
        .broadcast
        .statuses()
        .iter()
        .filter(|st| matches!(st.state.as_str(), "live" | "connecting" | "reconnecting"))
        .count();
    (recording, broadcasting)
}

/// Samakan pencegah sleep dengan keadaan sesi sebenarnya.
/// Dipanggil dari perintah mulai/berhenti dan polling status,
/// jadi sesi yang berakhir sendiri (galat, disk kritis) juga
/// melepas pencegah sleep.
fn refresh_sleep_guard(state: &AppState) {
    let (recording, broadcasting) = session_activity(state);
    state.sleep_guard.set(recording || broadcasting > 0);
}

#[tauri::command]
fn app_info(state: State<'_, AppState>) -> SettingsView {
    settings_view(&state)
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> SettingsView {
    settings_view(&state)
}

#[tauri::command]
fn list_devices() -> Result<Vec<DeviceDto>, String> {
    list_input_devices()
        .map(|devices| {
            devices
                .into_iter()
                .map(|d| DeviceDto {
                    index: d.index,
                    name: d.name,
                    is_default: d.is_default,
                    default_format: d.default_format,
                })
                .collect()
        })
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn start_monitor(
    app: AppHandle,
    state: State<'_, AppState>,
    selector: Option<String>,
) -> Result<EngineStatus, String> {
    // Format capture bisa berubah; cabang siaran berhenti dulu,
    // operator menyalakannya lagi dengan format baru.
    state.broadcast.stop_all();
    let mut guard = state
        .engine
        .lock()
        .map_err(|_| "state terkunci".to_string())?;
    if let Some(old) = guard.take() {
        old.stop();
    }
    let emit_handle = app.clone();
    let engine = Engine::start_with_hub(
        selector.as_deref(),
        state.hub.clone(),
        move |level: LevelEvent| {
            let _ = emit_handle.emit("kalam://level", level);
        },
    )?;
    let status = engine.status();
    *guard = Some(engine);
    Ok(status)
}

#[tauri::command]
fn stop_monitor(state: State<'_, AppState>) -> Result<(), String> {
    state.broadcast.stop_all();
    let mut guard = state
        .engine
        .lock()
        .map_err(|_| "state terkunci".to_string())?;
    if let Some(engine) = guard.take() {
        engine.stop();
    }
    Ok(())
}

#[tauri::command]
fn engine_status(state: State<'_, AppState>) -> EngineStatus {
    refresh_sleep_guard(&state);
    match state.engine.lock() {
        Ok(guard) => match guard.as_ref() {
            Some(engine) => engine.status(),
            None => EngineStatus::default(),
        },
        Err(_) => EngineStatus::default(),
    }
}

#[tauri::command]
fn set_gain(state: State<'_, AppState>, gain_db: f32) {
    if let Ok(guard) = state.engine.lock() {
        if let Some(engine) = guard.as_ref() {
            engine.set_gain_db(gain_db);
        }
    }
}

#[tauri::command]
fn start_recording(
    state: State<'_, AppState>,
    title: String,
    speaker: String,
) -> Result<RecordingStatus, String> {
    let guard = state
        .engine
        .lock()
        .map_err(|_| "state terkunci".to_string())?;
    let engine = guard
        .as_ref()
        .ok_or_else(|| "mic belum dipantau; pilih perangkat dulu".to_string())?;
    let (dir, custom_dir) = recordings_choice(&state);
    let format = state.broadcast.store.settings().recording_format;
    engine.start_recording(&dir, custom_dir, format, find_ffmpeg(), &title, &speaker)
}

/// Ganti format rekaman lokal. Berlaku untuk rekaman
/// berikutnya; tidak bisa diganti di tengah rekaman berjalan.
#[tauri::command]
fn set_recording_format(
    state: State<'_, AppState>,
    format: RecordingFormat,
) -> Result<SettingsView, String> {
    let guard = state
        .engine
        .lock()
        .map_err(|_| "state terkunci".to_string())?;
    if let Some(engine) = guard.as_ref() {
        if engine.status().recording.is_some() {
            return Err("Berhenti merekam dulu sebelum mengganti format rekaman.".to_string());
        }
    }
    drop(guard);
    state.broadcast.store.set_recording_format(format)?;
    Ok(settings_view(&state))
}

#[tauri::command]
fn stop_recording(state: State<'_, AppState>) -> Result<RecordingSummary, String> {
    let guard = state
        .engine
        .lock()
        .map_err(|_| "state terkunci".to_string())?;
    let engine = guard
        .as_ref()
        .ok_or_else(|| "mesin audio tidak berjalan".to_string())?;
    engine.stop_recording()
}

#[tauri::command]
fn recordings(state: State<'_, AppState>) -> Vec<RecordingFile> {
    // Hanya berkas di folder yang sedang dipakai; rekaman lama
    // di folder sebelumnya tidak dipindah dan tidak ditampilkan
    // dari sana.
    let (dir, _) = recordings_choice(&state);
    list_recordings(&dir)
}

fn ensure_not_recording(state: &AppState) -> Result<(), String> {
    let guard = state
        .engine
        .lock()
        .map_err(|_| "state terkunci".to_string())?;
    if let Some(engine) = guard.as_ref() {
        if engine.status().recording.is_some() {
            return Err("Berhenti merekam dulu sebelum mengganti folder rekaman.".to_string());
        }
    }
    Ok(())
}

/// Pilih folder rekaman lewat pemilih folder Windows. Pilihan
/// divalidasi ada dan bisa ditulis sebelum disimpan; batal
/// memilih tidak mengubah apa pun. Rekaman lama tidak dipindah.
#[tauri::command]
async fn pick_recordings_folder(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<SettingsView>, String> {
    ensure_not_recording(&state)?;
    let (current, _) = recordings_choice(&state);
    let initial = if current.is_dir() {
        current
    } else {
        default_recordings_dir()
    };
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title("Pilih folder rekaman Kalam")
            .set_directory(initial)
            .blocking_pick_folder()
    })
    .await
    .map_err(|e| format!("pemilih folder gagal dijalankan: {e}"))?;
    let Some(picked) = picked else {
        return Ok(None);
    };
    let dir = picked
        .into_path()
        .map_err(|e| format!("folder terpilih tidak terbaca: {e}"))?;
    validate_recordings_dir(&dir)?;
    // Memilih folder bawaan sendiri = kembali ke bawaan.
    let default_dir = default_recordings_dir();
    let same_as_default = match (dir.canonicalize(), default_dir.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => dir == default_dir,
    };
    state
        .broadcast
        .store
        .set_recordings_dir(if same_as_default {
            None
        } else {
            Some(dir.to_string_lossy().into_owned())
        })?;
    Ok(Some(settings_view(&state)))
}

/// Kembali ke folder bawaan Documents/Kalam/rekaman. Berkas di
/// folder pilihan sebelumnya tidak dipindah atau dihapus.
#[tauri::command]
fn reset_recordings_folder(state: State<'_, AppState>) -> Result<SettingsView, String> {
    ensure_not_recording(&state)?;
    state.broadcast.store.set_recordings_dir(None)?;
    Ok(settings_view(&state))
}

// ------------------------------------------------------------ pemutaran rekaman
//
// Protokol khusus `kalam-audio` menyajikan berkas rekaman ke elemen
// <audio> di UI. Hanya nama berkas (tanpa jalur) berekstensi
// .m4a/.mp3/.flac/.wav
// di dalam folder rekaman yang dilayani; permintaan Range didukung
// agar durasi terbaca dan posisi bisa dilompat. Berkas tidak pernah
// diubah. Di Windows WebView2 URL-nya http://kalam-audio.localhost/…,
// di platform lain kalam-audio://localhost/…

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Nama berkas rekaman yang aman: satu komponen nama,
/// .m4a/.mp3/.flac/.wav saja.
fn safe_recording_name(raw_path: &str) -> Option<String> {
    let decoded = percent_decode(raw_path.trim_start_matches('/'))?;
    let path = Path::new(&decoded);
    let mut components = path.components();
    let name = match (components.next(), components.next()) {
        (Some(Component::Normal(name)), None) => name.to_str()?.to_string(),
        _ => return None,
    };
    if name.contains(['/', '\\']) || name.starts_with('.') {
        return None;
    }
    let ext = Path::new(&name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !app_core::RECORDING_EXTENSIONS.contains(&ext.as_str()) {
        return None;
    }
    Some(name)
}

fn audio_response(
    status: tauri::http::StatusCode,
    content_type: &str,
    body: Vec<u8>,
    extra: &[(&str, String)],
) -> tauri::http::Response<Vec<u8>> {
    let mut builder = tauri::http::Response::builder()
        .status(status)
        .header(tauri::http::header::CONTENT_TYPE, content_type)
        .header(tauri::http::header::ACCEPT_RANGES, "bytes")
        .header(tauri::http::header::CONTENT_LENGTH, body.len().to_string());
    for (key, value) in extra {
        builder = builder.header(*key, value);
    }
    builder.body(body).unwrap_or_else(|_| {
        tauri::http::Response::builder()
            .status(tauri::http::StatusCode::INTERNAL_SERVER_ERROR)
            .body(Vec::new())
            .expect("respons kosong selalu valid")
    })
}

/// Parse header Range "bytes=start-end" / "bytes=start-" / "bytes=-suffix".
fn parse_range(header: &str, total: u64) -> Option<(u64, u64)> {
    let spec = header.trim().strip_prefix("bytes=")?;
    let (start_s, end_s) = spec.split_once('-')?;
    if total == 0 {
        return None;
    }
    if start_s.is_empty() {
        let suffix: u64 = end_s.parse().ok()?;
        if suffix == 0 {
            return None;
        }
        let start = total.saturating_sub(suffix);
        return Some((start, total - 1));
    }
    let start: u64 = start_s.parse().ok()?;
    if start >= total {
        return None;
    }
    let end: u64 = if end_s.is_empty() {
        total - 1
    } else {
        end_s.parse::<u64>().ok()?.min(total - 1)
    };
    if end < start {
        return None;
    }
    Some((start, end))
}

fn serve_recording_audio(
    dir: &Path,
    request: &tauri::http::Request<Vec<u8>>,
) -> tauri::http::Response<Vec<u8>> {
    use tauri::http::StatusCode;
    let Some(name) = safe_recording_name(request.uri().path()) else {
        return audio_response(
            StatusCode::BAD_REQUEST,
            "text/plain",
            b"nama berkas tidak valid".to_vec(),
            &[],
        );
    };
    let path = dir.join(&name);
    // Pastikan berkas hasil kanonik tetap di dalam folder rekaman.
    let (Ok(canon_dir), Ok(canon_path)) = (dir.canonicalize(), path.canonicalize()) else {
        return audio_response(
            StatusCode::NOT_FOUND,
            "text/plain",
            b"rekaman tidak ditemukan".to_vec(),
            &[],
        );
    };
    if !canon_path.starts_with(&canon_dir) {
        return audio_response(
            StatusCode::FORBIDDEN,
            "text/plain",
            b"di luar folder rekaman".to_vec(),
            &[],
        );
    }
    let lower = name.to_ascii_lowercase();
    let content_type = if lower.ends_with(".mp3") {
        "audio/mpeg"
    } else if lower.ends_with(".m4a") {
        "audio/mp4"
    } else if lower.ends_with(".flac") {
        "audio/flac"
    } else {
        "audio/wav"
    };
    let Ok(mut file) = std::fs::File::open(&canon_path) else {
        return audio_response(
            StatusCode::NOT_FOUND,
            "text/plain",
            b"rekaman tidak ditemukan".to_vec(),
            &[],
        );
    };
    let total = file.metadata().map(|m| m.len()).unwrap_or(0);
    let range_header = request
        .headers()
        .get(tauri::http::header::RANGE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    match range_header {
        Some(header) => match parse_range(&header, total) {
            Some((start, end)) => {
                let len = (end - start + 1) as usize;
                let mut body = vec![0u8; len];
                if file.seek(SeekFrom::Start(start)).is_err() || file.read_exact(&mut body).is_err()
                {
                    return audio_response(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "text/plain",
                        b"gagal membaca rekaman".to_vec(),
                        &[],
                    );
                }
                audio_response(
                    StatusCode::PARTIAL_CONTENT,
                    content_type,
                    body,
                    &[("Content-Range", format!("bytes {start}-{end}/{total}"))],
                )
            }
            None => audio_response(
                StatusCode::RANGE_NOT_SATISFIABLE,
                "text/plain",
                Vec::new(),
                &[("Content-Range", format!("bytes */{total}"))],
            ),
        },
        None => {
            let mut body = Vec::with_capacity(total as usize);
            if file.read_to_end(&mut body).is_err() {
                return audio_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "text/plain",
                    b"gagal membaca rekaman".to_vec(),
                    &[],
                );
            }
            audio_response(StatusCode::OK, content_type, body, &[])
        }
    }
}

#[cfg(test)]
mod audio_protocol_tests {
    use super::{parse_range, safe_recording_name};

    #[test]
    fn only_plain_recording_names_are_served() {
        assert_eq!(
            safe_recording_name("/2026-12-15_kajian.wav").as_deref(),
            Some("2026-12-15_kajian.wav")
        );
        assert_eq!(
            safe_recording_name("/nama%20berkas.MP3").as_deref(),
            Some("nama berkas.MP3")
        );
        assert_eq!(
            safe_recording_name("/2026-12-16_kajian.m4a").as_deref(),
            Some("2026-12-16_kajian.m4a")
        );
        assert_eq!(
            safe_recording_name("/2026-12-16_kajian.FLAC").as_deref(),
            Some("2026-12-16_kajian.FLAC")
        );
        assert!(safe_recording_name("/../rahasia.wav").is_none());
        assert!(safe_recording_name("/sub/berkas.wav").is_none());
        assert!(safe_recording_name("/..%2Frahasia.wav").is_none());
        assert!(safe_recording_name("/berkas.txt").is_none());
        assert!(safe_recording_name("/.tersembunyi.wav").is_none());
        assert!(safe_recording_name("/").is_none());
    }

    #[test]
    fn ranges_are_clamped_to_file_size() {
        assert_eq!(parse_range("bytes=0-99", 1000), Some((0, 99)));
        assert_eq!(parse_range("bytes=900-", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=-100", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=0-99999", 1000), Some((0, 999)));
        assert_eq!(parse_range("bytes=1000-", 1000), None);
        assert_eq!(parse_range("bytes=50-40", 1000), None);
        assert_eq!(parse_range("items=0-1", 1000), None);
    }
}

// ------------------------------------------------------------ editor rekaman
//
// Waveform asli, potong/fade/normalisasi, ekspor WAV baru dan
// MP3 bertag. Berkas asli tidak pernah ditimpa; pekerjaan berat
// berjalan di thread blocking agar UI tidak membeku.

#[tauri::command]
async fn editor_load(state: State<'_, AppState>, file_name: String) -> Result<EditorInfo, String> {
    let (dir, _) = recordings_choice(&state);
    tauri::async_runtime::spawn_blocking(move || app_core::editor::load_editor(&dir, &file_name))
        .await
        .map_err(|e| format!("editor gagal dijalankan: {e}"))?
}

#[tauri::command]
async fn editor_save_meta(
    state: State<'_, AppState>,
    file_name: String,
    meta: RecordingMeta,
) -> Result<(), String> {
    let (dir, _) = recordings_choice(&state);
    tauri::async_runtime::spawn_blocking(move || {
        app_core::editor::save_meta(&dir, &file_name, &meta)
    })
    .await
    .map_err(|e| format!("penanda gagal disimpan: {e}"))?
}

#[tauri::command]
async fn editor_export_wav(
    state: State<'_, AppState>,
    request: EditRequest,
) -> Result<EditResult, String> {
    ensure_not_recording(&state)?;
    let (dir, _) = recordings_choice(&state);
    tauri::async_runtime::spawn_blocking(move || app_core::editor::export_wav(&dir, &request))
        .await
        .map_err(|e| format!("ekspor WAV gagal dijalankan: {e}"))?
}

#[tauri::command]
async fn editor_export_mp3(
    state: State<'_, AppState>,
    request: EditRequest,
) -> Result<EditResult, String> {
    ensure_not_recording(&state)?;
    let (dir, _) = recordings_choice(&state);
    tauri::async_runtime::spawn_blocking(move || app_core::editor::export_mp3(&dir, &request))
        .await
        .map_err(|e| format!("ekspor MP3 gagal dijalankan: {e}"))?
}

// ------------------------------------------------------------ tujuan siaran

#[tauri::command]
fn save_destination(
    state: State<'_, AppState>,
    destination: Destination,
    secret: Option<String>,
) -> Result<SettingsView, String> {
    // Tujuan yang sedang jalan tidak diubah di tengah siaran.
    if state.broadcast.is_running(&destination.id) {
        return Err(format!(
            "{} sedang siaran; berhenti dulu sebelum mengubah pengaturan",
            destination.name
        ));
    }
    state
        .broadcast
        .store
        .save_destination(destination, secret.as_deref())?;
    Ok(settings_view(&state))
}

/// Saklar "Ikut disiarkan" di kartu tujuan Pengaturan.
/// Mematikan tujuan yang sedang siaran ikut menghentikannya,
/// supaya label Dilewati tidak tampil saat tujuan masih live.
/// Menyalakan tidak memulai siaran sendiri; tujuan ikut menyala
/// saat siaran dimulai, sama seperti pilihan di formulir.
///
/// Async + spawn_blocking: menghentikan cabang yang sedang
/// connecting bisa menunggu worker selesai, dan itu tidak boleh
/// membekukan UI.
#[tauri::command]
async fn set_destination_enabled(
    app: AppHandle,
    id: String,
    enabled: bool,
) -> Result<SettingsView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        state
            .broadcast
            .store
            .set_destination_enabled(&id, enabled)?;
        if !enabled {
            state.broadcast.stop(&id);
        }
        Ok(settings_view(&state))
    })
    .await
    .map_err(|e| format!("saklar tujuan gagal dijalankan: {e}"))?
}

#[tauri::command]
async fn delete_destination(app: AppHandle, id: String) -> Result<SettingsView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        state.broadcast.stop(&id);
        state.broadcast.store.delete_destination(&id)?;
        Ok(settings_view(&state))
    })
    .await
    .map_err(|e| format!("penghapusan tujuan gagal dijalankan: {e}"))?
}

fn capture_format(state: &AppState) -> Result<(u32, u16), String> {
    let guard = state
        .engine
        .lock()
        .map_err(|_| "state terkunci".to_string())?;
    let engine = guard
        .as_ref()
        .ok_or_else(|| "mic belum dipantau; pilih perangkat dulu di pengaturan".to_string())?;
    let status = engine.status();
    match (status.sample_rate, status.channels) {
        (Some(rate), Some(channels)) => Ok((rate, channels)),
        _ => Err("format mic belum terbaca; tunggu monitor mic jalan".to_string()),
    }
}

#[tauri::command]
fn start_destination(
    state: State<'_, AppState>,
    id: String,
    now_playing: Option<String>,
) -> Result<SettingsView, String> {
    let (rate, channels) = capture_format(&state)?;
    state
        .broadcast
        .start_destination(&id, rate, channels, now_playing)?;
    Ok(settings_view(&state))
}

/// Berhenti tujuan. Async + spawn_blocking supaya menunggu worker
/// yang sedang connecting selesai tidak membekukan UI; invoke di
/// UI tetap promise biasa.
#[tauri::command]
async fn stop_destination(app: AppHandle, id: String) -> Result<SettingsView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        state.broadcast.stop(&id);
        settings_view(&state)
    })
    .await
    .map_err(|e| format!("penghentian tujuan gagal dijalankan: {e}"))
}

#[tauri::command]
fn start_enabled_destinations(
    state: State<'_, AppState>,
    protocol: Option<Protocol>,
    now_playing: Option<String>,
) -> Result<SettingsView, String> {
    let (rate, channels) = capture_format(&state)?;
    let errors = state
        .broadcast
        .start_enabled(protocol, rate, channels, now_playing);
    if errors.is_empty() {
        Ok(settings_view(&state))
    } else {
        Err(errors.join("\n"))
    }
}

/// Judul kajian berubah di UI: cabang Shoutcast yang live
/// mengirimnya sebagai metadata judul tanpa putus audio.
#[tauri::command]
fn set_now_playing(state: State<'_, AppState>, title: Option<String>) {
    state.broadcast.set_now_playing(title);
}

#[tauri::command]
fn broadcast_status(state: State<'_, AppState>) -> Vec<BranchRuntime> {
    refresh_sleep_guard(&state);
    state.broadcast.statuses()
}

/// Sinkronkan judul, pemateri, dan penanda bab ke penanda sesi
/// rekaman yang sedang berjalan (pemulihan crash phase 1).
#[tauri::command]
fn update_session_meta(
    state: State<'_, AppState>,
    title: String,
    speaker: String,
    chapters: Vec<ChapterMark>,
) {
    if let Ok(guard) = state.engine.lock() {
        if let Some(engine) = guard.as_ref() {
            engine.update_session_meta(&title, &speaker, chapters);
        }
    }
}

/// Operator mengonfirmasi tutup walau sesi berjalan: hentikan
/// siaran, finalisasi rekaman lewat penghentian mesin, lalu
/// tutup jendela. Tanpa konfirmasi ini, CloseRequested dicegah
/// dan UI menampilkan modal konfirmasi.
#[tauri::command]
fn confirm_close_app(app: AppHandle, state: State<'_, AppState>) {
    state
        .allow_close
        .store(true, std::sync::atomic::Ordering::SeqCst);
    state.broadcast.stop_all();
    if let Ok(mut guard) = state.engine.lock() {
        if let Some(engine) = guard.take() {
            engine.stop();
        }
    }
    state.sleep_guard.set(false);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.close();
    } else {
        app.exit(0);
    }
}

#[tauri::command]
fn save_poster_image(file_name: String, base64_data: String) -> Result<String, String> {
    save_poster(&file_name, &base64_data)
}

#[tauri::command]
fn poster_preview_image(path: String) -> Option<String> {
    poster_preview(&path)
}

// ------------------------------------------------------------ FFmpeg satu klik

/// Pasang FFmpeg lewat winget resmi Windows atas klik dan
/// konfirmasi operator di UI. Kemajuan winget diteruskan sebagai
/// peristiwa kalam://ffmpeg-install; hasil akhir jujur termasuk
/// bila winget tidak ada atau gagal.
#[tauri::command]
async fn install_ffmpeg_one_click(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<FfmpegInstallResult, String> {
    use std::sync::atomic::Ordering;
    if state
        .ffmpeg_installing
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("Pemasangan FFmpeg sedang berjalan.".to_string());
    }
    let emit_handle = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        install_ffmpeg(|line| {
            let _ = emit_handle.emit("kalam://ffmpeg-install", line.to_string());
        })
    })
    .await;
    state.ffmpeg_installing.store(false, Ordering::SeqCst);
    result.map_err(|e| format!("pemasangan FFmpeg gagal dijalankan: {e}"))
}

// ------------------------------------------------------------ transkrip catatan
//
// Model dan mesin hanya diunduh atas klik operator; proses
// transkrip berjalan di latar dan bisa dibatalkan tanpa
// mengganggu rekaman/siaran.

#[tauri::command]
fn transcript_pack_status() -> TranscriptStatus {
    transcript_status()
}

#[tauri::command]
async fn transcript_download(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<TranscriptStatus, String> {
    use std::sync::atomic::Ordering;
    if state
        .transcript_busy
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("Transkrip atau unduhannya sedang berjalan.".to_string());
    }
    state.transcript_cancel.store(false, Ordering::SeqCst);
    let cancel = state.transcript_cancel.clone();
    let emit_handle = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        download_transcript_pack(&cancel, |progress| {
            let _ = emit_handle.emit("kalam://transcript-download", progress);
        })
    })
    .await;
    state.transcript_busy.store(false, Ordering::SeqCst);
    result.map_err(|e| format!("pemasangan model gagal dijalankan: {e}"))?
}

#[tauri::command]
fn transcript_cancel(state: State<'_, AppState>) {
    state
        .transcript_cancel
        .store(true, std::sync::atomic::Ordering::SeqCst);
}

#[tauri::command]
fn transcript_remove(state: State<'_, AppState>) -> Result<TranscriptStatus, String> {
    if state
        .transcript_busy
        .load(std::sync::atomic::Ordering::SeqCst)
    {
        return Err("Tunggu proses transkrip selesai dulu.".to_string());
    }
    remove_transcript_pack()
}

#[tauri::command]
fn transcript_load_note(state: State<'_, AppState>, file_name: String) -> Result<NoteView, String> {
    let (dir, _) = recordings_choice(&state);
    load_note(&dir, &file_name)
}

#[tauri::command]
fn transcript_save_note(
    state: State<'_, AppState>,
    file_name: String,
    text: String,
) -> Result<NoteView, String> {
    let (dir, _) = recordings_choice(&state);
    save_note(&dir, &file_name, &text)
}

#[tauri::command]
fn transcript_export_txt(
    state: State<'_, AppState>,
    file_name: String,
    text: String,
) -> Result<NoteView, String> {
    let (dir, _) = recordings_choice(&state);
    export_note_txt(&dir, &file_name, &text)
}

#[tauri::command]
async fn transcript_run(
    app: AppHandle,
    state: State<'_, AppState>,
    file_name: String,
) -> Result<TranscriptResult, String> {
    use std::sync::atomic::Ordering;
    if state
        .transcript_busy
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("Transkrip atau unduhannya sedang berjalan.".to_string());
    }
    state.transcript_cancel.store(false, Ordering::SeqCst);
    let cancel = state.transcript_cancel.clone();
    let (dir, _) = recordings_choice(&state);
    let emit_handle = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        transcribe_recording(&dir, &file_name, &cancel, |progress| {
            let _ = emit_handle.emit("kalam://transcript-progress", progress);
        })
    })
    .await;
    state.transcript_busy.store(false, Ordering::SeqCst);
    result.map_err(|e| format!("transkrip gagal dijalankan: {e}"))?
}

// ------------------------------------------------------------ phase 2: kesiapan & profil

#[derive(Serialize)]
struct ReadinessView {
    /// ready | local_only | not_ready
    summary: String,
    items: Vec<ReadinessItem>,
}

/// Checklist kesiapan satu layar dari pemeriksaan nyata: mesin
/// mic, FFmpeg tervalidasi, tujuan ikut disiarkan + rahasia
/// tersimpan, ruang disk folder rekaman, dan jangkauan jaringan
/// ke tujuan (probe TCP tanpa kredensial, tanpa membuka
/// stream). Async agar probe jaringan tidak membekukan UI.
#[tauri::command]
async fn readiness_check(app: AppHandle) -> Result<ReadinessView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let engine = match state.engine.lock() {
            Ok(guard) => guard.as_ref().map(|e| e.status()).unwrap_or_default(),
            Err(_) => EngineStatus::default(),
        };
        let settings = state.broadcast.store.settings();
        let (recordings_dir, custom_dir) =
            effective_recordings_dir(settings.recordings_dir.as_deref());
        let destinations: Vec<DestinationFact> = settings
            .destinations
            .iter()
            .map(|d| DestinationFact::from_destination(d, state.broadcast.store.has_secret(&d.id)))
            .collect();
        let ctx = ReadinessContext {
            mic_monitoring: engine.monitoring,
            mic_device: engine.device_name.clone(),
            mic_format: engine.format.clone(),
            mic_stalled: engine.mic_stalled,
            mic_error: engine.error.clone(),
            ffmpeg: ffmpeg_status(),
            recording_format: settings.recording_format,
            destinations,
            disk_free_bytes: disk_free_bytes(&recordings_dir),
            disk_folder_problem: if custom_dir {
                recordings_dir_problem(&recordings_dir).map(str::to_string)
            } else {
                None
            },
            sample_rate: engine.sample_rate.unwrap_or(48000),
            channels: engine.channels.unwrap_or(2),
            internet: Some(probe_internet(&settings.destinations)),
        };
        let items = evaluate_readiness(&ctx);
        ReadinessView {
            summary: readiness_summary(&items).to_string(),
            items,
        }
    })
    .await
    .map_err(|e| format!("checklist kesiapan gagal dijalankan: {e}"))
}

/// Uji koneksi satu tujuan tanpa live dan tanpa merekam. Hanya
/// keberadaan rahasia di brankas yang diperiksa; nilainya tidak
/// dibaca dan tidak dikirim, jadi kredensial dilaporkan jujur
/// tidak bisa dipastikan kecuali tujuan sedang live.
#[tauri::command]
async fn test_destination_connection(
    app: AppHandle,
    id: String,
) -> Result<DestinationTest, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let dest = state
            .broadcast
            .store
            .settings()
            .destinations
            .into_iter()
            .find(|d| d.id == id)
            .ok_or_else(|| "tujuan siaran tidak ditemukan".to_string())?;
        let running_state = state
            .broadcast
            .statuses()
            .into_iter()
            .find(|st| st.key == id)
            .map(|st| st.state);
        Ok(test_destination(
            &dest,
            state.broadcast.store.has_secret(&id),
            running_state.as_deref(),
        ))
    })
    .await
    .map_err(|e| format!("uji koneksi gagal dijalankan: {e}"))?
}

/// Ekspor profil operator (tujuan tanpa rahasia + format
/// rekaman) sebagai JSON untuk dipindah ke laptop lain.
#[tauri::command]
fn export_profile(state: State<'_, AppState>) -> Result<String, String> {
    state.broadcast.store.export_profile()
}

/// Impor profil hasil ekspor Kalam. Tujuan impor ber-id baru
/// tanpa rahasia; kolom rahasia di berkas diabaikan dan
/// dilaporkan. Mengembalikan ringkasan + pengaturan terbaru.
#[derive(Serialize)]
struct ProfileImportView {
    summary: app_core::broadcast::ProfileImportSummary,
    settings: SettingsView,
}

#[tauri::command]
fn import_profile(state: State<'_, AppState>, text: String) -> Result<ProfileImportView, String> {
    let summary = state.broadcast.store.import_profile(&text)?;
    Ok(ProfileImportView {
        summary,
        settings: settings_view(&state),
    })
}

// ------------------------------------------------------------ update

#[tauri::command]
async fn check_for_update() -> Result<UpdateCheck, String> {
    let version = env!("CARGO_PKG_VERSION").to_string();
    // Hanya membaca manifest GitHub Releases publik di alamat
    // bawaan; unduh/pasang menunggu klik operator.
    tauri::async_runtime::spawn_blocking(move || check_update(&version))
        .await
        .map_err(|e| format!("pemeriksaan update gagal dijalankan: {e}"))
}

// ------------------------------------------------------------ tautan keluar
//
// window.open di dalam WebView Tauri tidak membuka browser sistem,
// dan plugin opener tidak terpasang. Perintah ini membuka alamat
// yang memang dipakai UI (repo/rilis/panduan kontribusi dan unduhan
// update dari manifest GitHub) di browser bawaan operator. Daftar
// host dibatasi supaya perintah ini tidak jadi pembuka alamat
// sembarangan.

fn validate_external_url(url: &str) -> Result<(), String> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| "tautan harus berawalan https://".to_string())?;
    if url.chars().any(|c| {
        c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | '`' | '<' | '>' | '\\')
    }) {
        return Err("tautan mengandung karakter yang tidak diizinkan".to_string());
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return Err("tautan tidak boleh mengandung kredensial".to_string());
    }
    let host = authority.split(':').next().unwrap_or("");
    match host {
        "github.com" => {
            let path = rest.strip_prefix(authority).unwrap_or("");
            if path == "/AarsyDesign/kalam" || path.starts_with("/AarsyDesign/kalam/") {
                Ok(())
            } else {
                Err("tautan GitHub di luar repo Kalam tidak dibuka".to_string())
            }
        }
        // Alamat aset rilis hasil pengalihan unduhan GitHub.
        "objects.githubusercontent.com" | "release-assets.githubusercontent.com" => Ok(()),
        _ => Err(format!("host tautan tidak diizinkan: {host}")),
    }
}

#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    validate_external_url(&url)?;
    #[cfg(windows)]
    let spawned = {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", &url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
    };
    #[cfg(target_os = "macos")]
    let spawned = std::process::Command::new("open").arg(&url).spawn();
    #[cfg(not(any(windows, target_os = "macos")))]
    let spawned = std::process::Command::new("xdg-open").arg(&url).spawn();
    spawned
        .map(|_| ())
        .map_err(|e| format!("browser gagal dibuka: {e}"))
}

#[cfg(test)]
mod external_url_tests {
    use super::validate_external_url;

    #[test]
    fn only_kalam_github_links_open() {
        assert!(validate_external_url("https://github.com/AarsyDesign/kalam").is_ok());
        assert!(
            validate_external_url("https://github.com/AarsyDesign/kalam/releases/latest").is_ok()
        );
        assert!(validate_external_url(
            "https://github.com/AarsyDesign/kalam/releases/download/v0.3.1/Kalam-setup.exe"
        )
        .is_ok());
        assert!(validate_external_url(
            "https://release-assets.githubusercontent.com/github-production-release-asset/1/2"
        )
        .is_ok());
        assert!(validate_external_url("https://github.com/orang/lain").is_err());
        assert!(
            validate_external_url("https://github.com.evil.example/AarsyDesign/kalam").is_err()
        );
        assert!(validate_external_url("http://github.com/AarsyDesign/kalam").is_err());
        assert!(validate_external_url("https://user@github.com/AarsyDesign/kalam").is_err());
        assert!(validate_external_url("https://github.com/AarsyDesign/kalam \" & calc").is_err());
        assert!(validate_external_url("file:///C:/Windows/System32/calc.exe").is_err());
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .register_uri_scheme_protocol("kalam-audio", |ctx, request| {
            let dir = ctx
                .app_handle()
                .try_state::<AppState>()
                .map(|state| recordings_choice(&state).0)
                .unwrap_or_else(default_recordings_dir);
            serve_recording_audio(&dir, &request)
        })
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            app_info,
            get_settings,
            list_devices,
            start_monitor,
            stop_monitor,
            engine_status,
            set_gain,
            start_recording,
            stop_recording,
            recordings,
            editor_load,
            editor_save_meta,
            editor_export_wav,
            editor_export_mp3,
            pick_recordings_folder,
            reset_recordings_folder,
            set_recording_format,
            save_destination,
            set_destination_enabled,
            delete_destination,
            start_destination,
            stop_destination,
            start_enabled_destinations,
            broadcast_status,
            update_session_meta,
            confirm_close_app,
            set_now_playing,
            save_poster_image,
            poster_preview_image,
            install_ffmpeg_one_click,
            transcript_pack_status,
            transcript_download,
            transcript_cancel,
            transcript_remove,
            transcript_load_note,
            transcript_save_note,
            transcript_export_txt,
            transcript_run,
            readiness_check,
            test_destination_connection,
            export_profile,
            import_profile,
            check_for_update,
            open_external_url
        ])
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if let Some(state) = window.app_handle().try_state::<AppState>() {
                    let (recording, broadcasting) = session_activity(&state);
                    let allowed = state.allow_close.load(std::sync::atomic::Ordering::SeqCst);
                    if (recording || broadcasting > 0) && !allowed {
                        // Sesi berjalan: jangan putus diam-diam.
                        // UI menampilkan modal konfirmasi; pilihan
                        // tetap tutup masuk lewat confirm_close_app.
                        api.prevent_close();
                        let _ = window.emit(
                            "kalam://close-requested",
                            serde_json::json!({
                                "recording": recording,
                                "broadcasting": broadcasting,
                            }),
                        );
                        return;
                    }
                    state.sleep_guard.set(false);
                    state.broadcast.stop_all();
                    if let Ok(mut guard) = state.engine.lock() {
                        if let Some(engine) = guard.take() {
                            engine.stop();
                        }
                    }
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("gagal menjalankan Kalam");
}
