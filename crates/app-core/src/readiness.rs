//! Phase 2 Kalam v0.3.4: checklist kesiapan satu layar dan uji
//! koneksi tujuan tanpa benar-benar live.
//!
//! Checklist hanya melaporkan hasil pemeriksaan nyata: keadaan
//! mesin mic, status FFmpeg yang sudah divalidasi, tujuan yang
//! ikut disiarkan beserta rahasia tersimpannya, ruang disk folder
//! rekaman, dan jangkauan jaringan ke tujuan (atau host manifest
//! update bila tidak ada tujuan). Tidak ada badge karangan.
//!
//! Uji koneksi tujuan TIDAK membuka stream publik dan tidak
//! merekam: hanya sambungan TCP (plus, untuk Icecast/Shoutcast,
//! permintaan GET halaman status tanpa kredensial, dan untuk
//! RTMP polos jabat tangan protokol tanpa publish). Karena kata
//! sandi source/Stream Key tidak dikirim, kredensial dilaporkan
//! jujur "tidak bisa dipastikan" — membuktikannya hanya bisa
//! dengan benar-benar live, dan itu keputusan operator.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::broadcast::{Destination, FfmpegStatus, Protocol};
use crate::{RecordingFormat, MIN_DISK_FREE_TO_START_BYTES};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(4);
const READ_TIMEOUT: Duration = Duration::from_millis(2500);

// ---------------------------------------------------------------- checklist

/// Satu baris checklist kesiapan. `code` adalah kunci stabil
/// untuk teks Indonesia/Arab di UI; `detail`/`fix` adalah teks
/// Indonesia dari backend sebagai cadangan dan untuk log.
#[derive(Debug, Clone, Serialize)]
pub struct ReadinessItem {
    /// mic | ffmpeg | destination | disk | internet
    pub id: String,
    /// ok | warn | fail | unknown
    pub state: String,
    pub code: String,
    pub detail: String,
    pub fix: Option<String>,
    /// Nilai dinamis netral bahasa (nama perangkat, angka disk,
    /// nama tujuan) yang ditampilkan apa adanya.
    pub value: Option<String>,
}

fn item(
    id: &str,
    state: &str,
    code: &str,
    detail: impl Into<String>,
    fix: Option<&str>,
    value: Option<String>,
) -> ReadinessItem {
    ReadinessItem {
        id: id.to_string(),
        state: state.to_string(),
        code: code.to_string(),
        detail: detail.into(),
        fix: fix.map(str::to_string),
        value,
    }
}

/// Fakta satu tujuan untuk checklist.
#[derive(Debug, Clone)]
pub struct DestinationFact {
    pub name: String,
    pub enabled: bool,
    pub implemented: bool,
    pub valid: bool,
    pub validation_error: Option<String>,
    pub has_secret: bool,
}

impl DestinationFact {
    pub fn from_destination(dest: &Destination, has_secret: bool) -> Self {
        let validation = dest.validate();
        Self {
            name: dest.name.clone(),
            enabled: dest.enabled,
            implemented: dest.protocol.is_implemented(),
            valid: validation.is_ok(),
            validation_error: validation.err(),
            has_secret,
        }
    }
}

/// Hasil probe jaringan untuk baris internet.
#[derive(Debug, Clone)]
pub struct InternetProbe {
    /// Label target yang diuji, mis. "radio.contoh.id:8005".
    pub target: String,
    /// true bila target adalah tujuan siaran operator; false bila
    /// host manifest update (tidak ada tujuan ikut disiarkan).
    pub is_destination: bool,
    pub reachable: bool,
    pub latency_ms: Option<u64>,
    pub error: Option<String>,
}

/// Semua fakta nyata yang dinilai checklist. Lapisan Tauri
/// mengumpulkannya dari mesin, pengaturan, dan probe jaringan;
/// penilaian di sini murni agar teruji tanpa perangkat/server.
#[derive(Debug, Clone)]
pub struct ReadinessContext {
    pub mic_monitoring: bool,
    pub mic_device: Option<String>,
    pub mic_format: Option<String>,
    pub mic_stalled: bool,
    pub mic_error: Option<String>,
    pub ffmpeg: FfmpegStatus,
    pub recording_format: RecordingFormat,
    pub destinations: Vec<DestinationFact>,
    pub disk_free_bytes: Option<u64>,
    pub disk_folder_problem: Option<String>,
    pub sample_rate: u32,
    pub channels: u16,
    pub internet: Option<InternetProbe>,
}

fn fmt_bytes(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1024.0 {
        format!("{:.1} GB", mb / 1024.0).replace('.', ",")
    } else {
        format!("{:.0} MB", mb)
    }
}

/// Nilai lima baris checklist dari fakta nyata.
pub fn evaluate_readiness(ctx: &ReadinessContext) -> Vec<ReadinessItem> {
    let mut items = Vec::with_capacity(5);

    // Mikrofon
    if ctx.mic_stalled {
        items.push(item(
            "mic",
            "fail",
            "mic_stalled",
            "Mikrofon tidak mengirim audio.",
            Some("Periksa mic, kabel/receiver, dan perangkat terpilih di Pengaturan, lalu bicara untuk melihat meter bergerak."),
            ctx.mic_device.clone(),
        ));
    } else if !ctx.mic_monitoring {
        items.push(item(
            "mic",
            "fail",
            "mic_off",
            "Mikrofon belum dipantau.",
            Some("Pilih mikrofon di Pengaturan, lalu bicara untuk melihat meter bergerak."),
            ctx.mic_error.clone(),
        ));
    } else {
        let value = match (&ctx.mic_device, &ctx.mic_format) {
            (Some(d), Some(f)) => Some(format!("{d} · {f}")),
            (Some(d), None) => Some(d.clone()),
            _ => None,
        };
        items.push(item(
            "mic",
            "ok",
            "mic_ok",
            "Mikrofon terpantau. Bicara sebentar dan pastikan meter bergerak, puncak di bawah 0 dB.",
            None,
            value,
        ));
    }

    // FFmpeg
    let enabled_dests = ctx
        .destinations
        .iter()
        .filter(|d| d.enabled && d.implemented)
        .count();
    if ctx.ffmpeg.found {
        items.push(item(
            "ffmpeg",
            "ok",
            "ffmpeg_ok",
            "FFmpeg pendamping siap.",
            None,
            ctx.ffmpeg.version.clone(),
        ));
    } else if ctx.recording_format.needs_ffmpeg() || enabled_dests > 0 {
        items.push(item(
            "ffmpeg",
            "fail",
            "ffmpeg_missing_needed",
            "FFmpeg belum ada, padahal dibutuhkan format rekaman atau tujuan siaran ini.",
            Some("Pasang FFmpeg lewat tombol di Pengaturan, letakkan ffmpeg.exe di samping kalam.exe, atau pilih format WAV untuk rekaman lokal saja."),
            None,
        ));
    } else {
        items.push(item(
            "ffmpeg",
            "warn",
            "ffmpeg_missing_wav_only",
            "FFmpeg belum ada. Rekaman WAV lokal tetap jalan, tetapi siaran dan format M4A/MP3/FLAC membutuhkannya.",
            Some("Pasang FFmpeg lewat tombol di Pengaturan bila ingin menyiarkan atau memakai format terkompresi."),
            None,
        ));
    }

    // Tujuan siaran
    let enabled: Vec<&DestinationFact> = ctx.destinations.iter().filter(|d| d.enabled).collect();
    if enabled.is_empty() {
        items.push(item(
            "destination",
            "warn",
            "dest_none",
            "Belum ada tujuan yang ikut disiarkan. Rekaman lokal tetap bisa jalan tanpa siaran.",
            Some("Tambahkan tujuan di Pengaturan, atau nyalakan saklar Ikut disiarkan pada tujuan yang ada."),
            None,
        ));
    } else {
        let mut problems: Vec<String> = Vec::new();
        for d in &enabled {
            if !d.implemented {
                problems.push(format!("{}: protokol belum aktif", d.name));
            } else if !d.valid {
                problems.push(format!(
                    "{}: {}",
                    d.name,
                    d.validation_error
                        .as_deref()
                        .unwrap_or("pengaturan belum lengkap")
                ));
            } else if !d.has_secret {
                problems.push(format!("{}: kata sandi/Stream Key belum disimpan", d.name));
            }
        }
        if problems.is_empty() {
            items.push(item(
                "destination",
                "ok",
                "dest_ok",
                "Tujuan ikut disiarkan lengkap dengan rahasia tersimpan. Pakai tombol Uji Koneksi di kartu tujuan untuk memeriksa jangkauan server tanpa live.",
                None,
                Some(
                    enabled
                        .iter()
                        .map(|d| d.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", "),
                ),
            ));
        } else {
            items.push(item(
                "destination",
                "fail",
                "dest_problem",
                "Ada tujuan ikut disiarkan yang belum siap.",
                Some("Lengkapi tujuan bermasalah di Pengaturan, termasuk kata sandi source atau Stream Key-nya."),
                Some(problems.join("; ")),
            ));
        }
    }

    // Disk
    if let Some(problem) = &ctx.disk_folder_problem {
        items.push(item(
            "disk",
            "fail",
            "disk_folder_problem",
            "Folder rekaman pilihan bermasalah.",
            Some("Pilih folder rekaman yang ada dan bisa ditulis di Pengaturan, atau kembali ke folder bawaan."),
            Some(problem.clone()),
        ));
    } else {
        match ctx.disk_free_bytes {
            None => items.push(item(
                "disk",
                "unknown",
                "disk_unknown",
                "Ruang disk bebas tidak bisa diperiksa di laptop ini.",
                Some("Periksa ruang bebas folder rekaman secara manual sebelum kajian panjang."),
                None,
            )),
            Some(free) => {
                let per_hour = ctx
                    .recording_format
                    .approx_bytes_per_hour(ctx.sample_rate, ctx.channels)
                    .max(1);
                let minutes = free as f64 / per_hour as f64 * 60.0;
                let value = Some(format!(
                    "{} · ±{:.0} min {}",
                    fmt_bytes(free),
                    minutes,
                    ctx.recording_format.label()
                ));
                if free < MIN_DISK_FREE_TO_START_BYTES {
                    items.push(item(
                        "disk",
                        "fail",
                        "disk_critical",
                        "Ruang disk folder rekaman terlalu sempit untuk memulai rekaman.",
                        Some("Kosongkan ruang disk atau pilih folder rekaman lain di Pengaturan."),
                        value,
                    ));
                } else if free < per_hour {
                    items.push(item(
                        "disk",
                        "warn",
                        "disk_low",
                        "Ruang disk kira-kira tidak cukup satu jam untuk format rekaman ini.",
                        Some("Kosongkan ruang disk, atau ganti format rekaman yang lebih ramping (M4A/MP3)."),
                        value,
                    ));
                } else {
                    items.push(item(
                        "disk",
                        "ok",
                        "disk_ok",
                        "Ruang disk folder rekaman lega untuk format ini.",
                        None,
                        value,
                    ));
                }
            }
        }
    }

    // Internet
    match &ctx.internet {
        None => items.push(item(
            "internet",
            "unknown",
            "net_unknown",
            "Jangkauan internet belum diperiksa.",
            Some("Tekan Periksa Kesiapan untuk menguji jangkauan server tujuan."),
            None,
        )),
        Some(probe) if probe.reachable => {
            let value = Some(match probe.latency_ms {
                Some(ms) => format!("{} · {} ms", probe.target, ms),
                None => probe.target.clone(),
            });
            items.push(item(
                "internet",
                "ok",
                "net_ok",
                "Server tujuan terjangkau dari laptop ini.",
                None,
                value,
            ));
        }
        Some(probe) if probe.is_destination => {
            items.push(item(
                "internet",
                "fail",
                "net_fail_dest",
                "Server tujuan tidak terjangkau. Siaran kemungkinan gagal, tetapi rekaman lokal tetap jalan.",
                Some("Periksa koneksi internet laptop, host, dan port tujuan. Rekaman lokal tidak bergantung internet."),
                Some(match &probe.error {
                    Some(e) => format!("{} · {e}", probe.target),
                    None => probe.target.clone(),
                }),
            ));
        }
        Some(probe) => {
            items.push(item(
                "internet",
                "warn",
                "net_fail_local",
                "Internet tidak terjangkau saat ini. Rekaman lokal tetap jalan; siaran dan pemeriksaan update membutuhkan internet.",
                Some("Periksa koneksi internet laptop bila ingin menyiarkan."),
                Some(probe.target.clone()),
            ));
        }
    }

    items
}

/// Ringkasan checklist: "ready" semua hijau, "local_only" hanya
/// peringatan tanpa kegagalan (rekaman lokal siap), "not_ready"
/// ada yang gagal.
pub fn readiness_summary(items: &[ReadinessItem]) -> &'static str {
    if items.iter().any(|i| i.state == "fail") {
        "not_ready"
    } else if items.iter().all(|i| i.state == "ok") {
        "ready"
    } else {
        "local_only"
    }
}

// ---------------------------------------------------------------- endpoint

/// Host/port tujuan dari pengaturannya. Untuk RTMP/SRT alamat
/// server diurai; port bawaan RTMP 1935, RTMPS 443, SRT 9000.
pub fn endpoint_of(dest: &Destination) -> Option<(String, u16)> {
    match dest.protocol {
        Protocol::Icecast | Protocol::Shoutcast => {
            let host = dest.host.trim();
            if host.is_empty() || dest.port == 0 {
                None
            } else {
                Some((host.to_string(), dest.port))
            }
        }
        Protocol::Rtmp | Protocol::Srt => parse_server_endpoint(&dest.server_url),
    }
}

/// Urai `rtmp://host[:port]/app`, `rtmps://…`, `srt://…`
/// menjadi (host, port). Host IPv6 dalam kurung siku didukung.
pub fn parse_server_endpoint(url: &str) -> Option<(String, u16)> {
    let (scheme, rest) = url.trim().split_once("://")?;
    let default_port = match scheme.to_ascii_lowercase().as_str() {
        "rtmp" => 1935,
        "rtmps" => 443,
        "srt" => 9000,
        _ => return None,
    };
    let authority = rest.split(['/', '?', '#']).next()?.trim();
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    if let Some(stripped) = authority.strip_prefix('[') {
        let (host, tail) = stripped.split_once(']')?;
        if host.is_empty() {
            return None;
        }
        let port = match tail.strip_prefix(':') {
            Some(p) => p.parse().ok()?,
            None if tail.is_empty() => default_port,
            None => return None,
        };
        return Some((host.to_string(), port));
    }
    match authority.rsplit_once(':') {
        Some((host, port)) if !host.is_empty() => Some((host.to_string(), port.parse().ok()?)),
        _ => Some((authority.to_string(), default_port)),
    }
}

/// Sambung TCP ke host:port dengan batas waktu DNS dan koneksi.
/// Mengembalikan socket dan latensi sambung (ms).
fn connect_tcp(host: &str, port: u16) -> Result<(TcpStream, u64), String> {
    let started = Instant::now();
    // DNS std tidak punya timeout; jalankan di thread terpisah
    // agar resolver yang menggantung tidak membekukan checklist.
    let (tx, rx) = mpsc::channel();
    let host_owned = host.to_string();
    std::thread::spawn(move || {
        let result = (host_owned.as_str(), port)
            .to_socket_addrs()
            .map(|addrs| addrs.collect::<Vec<_>>());
        let _ = tx.send(result);
    });
    let addrs = match rx.recv_timeout(CONNECT_TIMEOUT) {
        Ok(Ok(addrs)) if !addrs.is_empty() => addrs,
        Ok(Ok(_)) => return Err(format!("nama server {host} tidak menghasilkan alamat")),
        Ok(Err(e)) => return Err(format!("nama server {host} tidak bisa diurai: {e}")),
        Err(_) => return Err(format!("penguraian nama server {host} terlalu lama")),
    };
    let mut last_err = String::new();
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
            Ok(stream) => {
                let _ = stream.set_read_timeout(Some(READ_TIMEOUT));
                let _ = stream.set_write_timeout(Some(READ_TIMEOUT));
                return Ok((stream, started.elapsed().as_millis() as u64));
            }
            Err(e) => last_err = e.to_string(),
        }
    }
    Err(format!("sambungan ke {host}:{port} gagal: {last_err}"))
}

/// Probe jangkauan untuk baris internet checklist: tujuan ikut
/// disiarkan pertama yang aktif, atau host manifest update bila
/// tidak ada tujuan. Hanya sambungan TCP, tanpa kredensial dan
/// tanpa membuka stream.
pub fn probe_internet(destinations: &[Destination]) -> InternetProbe {
    let target = destinations
        .iter()
        .filter(|d| d.enabled && d.protocol.is_implemented())
        .find_map(|d| endpoint_of(d).map(|ep| (ep, true)));
    let ((host, port), is_destination) = match target {
        Some(found) => found,
        None => (("github.com".to_string(), 443), false),
    };
    let label = format!("{host}:{port}");
    match connect_tcp(&host, port) {
        Ok((_stream, latency)) => InternetProbe {
            target: label,
            is_destination,
            reachable: true,
            latency_ms: Some(latency),
            error: None,
        },
        Err(e) => InternetProbe {
            target: label,
            is_destination,
            reachable: false,
            latency_ms: None,
            error: Some(e),
        },
    }
}

// ---------------------------------------------------------------- uji tujuan

/// Hasil uji koneksi satu tujuan tanpa live dan tanpa merekam.
#[derive(Debug, Clone, Serialize)]
pub struct DestinationTest {
    pub id: String,
    pub name: String,
    /// ok | failed | unknown
    pub state: String,
    pub reachable: bool,
    /// verified | unverified | missing | not_applicable
    pub credentials: String,
    pub code: String,
    pub detail: String,
    pub fix: Option<String>,
    pub latency_ms: Option<u64>,
}

fn test_result(
    dest: &Destination,
    state: &str,
    reachable: bool,
    credentials: &str,
    code: &str,
    detail: impl Into<String>,
    fix: Option<&str>,
    latency_ms: Option<u64>,
) -> DestinationTest {
    DestinationTest {
        id: dest.id.clone(),
        name: dest.name.clone(),
        state: state.to_string(),
        reachable,
        credentials: credentials.to_string(),
        code: code.to_string(),
        detail: detail.into(),
        fix: fix.map(str::to_string),
        latency_ms,
    }
}

/// Baca kepala respons HTTP/ICY secukupnya untuk mengenali jenis
/// server. Permintaan GET tanpa kredensial: halaman status
/// publik, bukan koneksi source, jadi tidak membuka stream.
fn http_probe_head(stream: &mut TcpStream, host: &str) -> String {
    let request =
        format!("GET / HTTP/1.0\r\nHost: {host}\r\nUser-Agent: Kalam\r\nConnection: close\r\n\r\n");
    if stream.write_all(request.as_bytes()).is_err() {
        return String::new();
    }
    let mut buf = [0u8; 2048];
    let mut head = String::new();
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                head.push_str(&String::from_utf8_lossy(&buf[..n]));
                if head.len() >= 2048 || head.contains("\r\n\r\n") {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    head
}

/// Jabat tangan RTMP polos (C0/C1 -> S0/S1/S2) tanpa publish:
/// membuktikan port menjawab protokol RTMP, tidak membuka
/// stream dan tidak mengirim Stream Key.
fn rtmp_handshake(stream: &mut TcpStream) -> bool {
    let mut c0c1 = vec![0u8; 1537];
    c0c1[0] = 3;
    // Waktu dan byte acak C1 tidak divalidasi server untuk
    // jabat tangan; nol diterima server RTMP umum.
    if stream.write_all(&c0c1).is_err() {
        return false;
    }
    let mut buf = [0u8; 1537];
    let mut read = 0usize;
    while read < buf.len() {
        match stream.read(&mut buf[read..]) {
            Ok(0) => break,
            Ok(n) => read += n,
            Err(_) => break,
        }
    }
    read >= 1537 && buf[0] == 3
}

/// Uji satu tujuan. `secret_present` hanya keberadaan rahasia di
/// brankas; nilainya tidak pernah dibaca untuk uji ini.
/// `running_state` adalah status cabang saat ini bila ada:
/// tujuan yang sedang live sudah terbukti, tidak diganggu.
pub fn test_destination(
    dest: &Destination,
    secret_present: bool,
    running_state: Option<&str>,
) -> DestinationTest {
    if running_state == Some("live") {
        return test_result(
            dest,
            "ok",
            true,
            "verified",
            "test_live",
            "Tujuan ini sedang live sekarang, jadi koneksi dan kredensialnya sudah terbukti. Uji tidak membuka sambungan baru.",
            None,
            None,
        );
    }
    if matches!(running_state, Some("connecting") | Some("reconnecting")) {
        return test_result(
            dest,
            "unknown",
            false,
            "unverified",
            "test_connecting",
            "Tujuan ini sedang menyambung. Tunggu statusnya menjadi Terhubung atau Gagal, lalu uji lagi bila perlu.",
            None,
            None,
        );
    }
    if let Err(e) = dest.validate() {
        return test_result(
            dest,
            "failed",
            false,
            "not_applicable",
            "test_invalid",
            format!("Pengaturan tujuan belum lengkap: {e}"),
            Some("Lengkapi pengaturan tujuan ini di Pengaturan, lalu uji lagi."),
            None,
        );
    }
    if !dest.protocol.is_implemented() {
        return test_result(
            dest,
            "unknown",
            false,
            "not_applicable",
            "test_not_implemented",
            "Protokol tujuan ini belum aktif di versi Kalam ini, jadi koneksinya belum bisa diuji.",
            None,
            None,
        );
    }
    if !secret_present {
        return test_result(
            dest,
            "failed",
            false,
            "missing",
            "test_no_secret",
            "Kata sandi source atau Stream Key tujuan ini belum disimpan.",
            Some("Isi kata sandi source atau Stream Key pada kartu tujuan di Pengaturan, lalu uji lagi."),
            None,
        );
    }
    let Some((host, port)) = endpoint_of(dest) else {
        return test_result(
            dest,
            "failed",
            false,
            "not_applicable",
            "test_bad_endpoint",
            "Alamat server tujuan ini tidak bisa diurai menjadi host dan port.",
            Some("Periksa host, port, atau alamat server tujuan ini di Pengaturan."),
            None,
        );
    };
    let (mut stream, latency) = match connect_tcp(&host, port) {
        Ok(pair) => pair,
        Err(e) => {
            return test_result(
                dest,
                "failed",
                false,
                "unverified",
                "test_unreachable",
                format!("Server tidak terjangkau: {e}"),
                Some("Periksa koneksi internet laptop, host, dan port tujuan. Bila server memakai port TLS, port source biasanya berbeda."),
                None,
            );
        }
    };

    match dest.protocol {
        Protocol::Icecast | Protocol::Shoutcast => {
            let head = http_probe_head(&mut stream, &host);
            let lower = head.to_ascii_lowercase();
            let recognized = if dest.protocol == Protocol::Icecast {
                lower.contains("icecast")
            } else {
                lower.contains("shoutcast") || lower.contains("icy") || lower.contains("dnas")
            };
            if recognized {
                test_result(
                    dest,
                    "unknown",
                    true,
                    "unverified",
                    "test_reachable_creds_unverified",
                    "Server terjangkau dan menjawab sebagai server stream. Kata sandi tidak bisa dipastikan tanpa membuka stream, dan uji ini sengaja tidak membukanya; kata sandi terbukti saat siaran pertama berhasil terhubung.",
                    Some("Bila siaran nanti ditolak, periksa nama pengguna dan kata sandi source dari panel server."),
                    Some(latency),
                )
            } else if !head.is_empty() {
                test_result(
                    dest,
                    "unknown",
                    true,
                    "unverified",
                    "test_tcp_only",
                    "Port terbuka dan menjawab, tetapi jawabannya tidak dikenali sebagai server stream ini. Kata sandi belum bisa dipastikan.",
                    Some("Periksa host dan port: port ini mungkin layanan lain atau port TLS, bukan port source."),
                    Some(latency),
                )
            } else {
                test_result(
                    dest,
                    "unknown",
                    true,
                    "unverified",
                    "test_tcp_only",
                    "Port terbuka, tetapi server tidak menjawab permintaan status. Kata sandi belum bisa dipastikan.",
                    Some("Periksa host dan port tujuan, lalu coba siaran singkat bila operator siap."),
                    Some(latency),
                )
            }
        }
        Protocol::Rtmp => {
            let tls = dest
                .server_url
                .trim()
                .to_ascii_lowercase()
                .starts_with("rtmps://");
            if tls {
                test_result(
                    dest,
                    "unknown",
                    true,
                    "unverified",
                    "test_rtmps_tcp_only",
                    "Server RTMPS terjangkau. Stream Key tidak bisa dipastikan tanpa benar-benar live, dan uji ini sengaja tidak membuka stream.",
                    Some("Bila siaran nanti ditolak, periksa alamat server dan Stream Key dari sesi Live Stream."),
                    Some(latency),
                )
            } else if rtmp_handshake(&mut stream) {
                test_result(
                    dest,
                    "unknown",
                    true,
                    "unverified",
                    "test_rtmp_handshake",
                    "Server menjawab jabat tangan RTMP. Stream Key tidak bisa dipastikan tanpa publish, dan uji ini sengaja tidak membuka stream.",
                    Some("Bila siaran nanti ditolak, periksa alamat server dan Stream Key."),
                    Some(latency),
                )
            } else {
                test_result(
                    dest,
                    "failed",
                    true,
                    "unverified",
                    "test_rtmp_no_handshake",
                    "Port terbuka, tetapi tidak menjawab jabat tangan RTMP. Ini kemungkinan bukan server RTMP polos.",
                    Some("Periksa alamat server dan port. Untuk RTMPS (TLS) alamat harus diawali rtmps://."),
                    Some(latency),
                )
            }
        }
        Protocol::Srt => unreachable!("SRT sudah ditangani di atas"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn dest(protocol: Protocol) -> Destination {
        Destination {
            id: "uji".into(),
            name: "Tujuan Uji".into(),
            protocol,
            enabled: true,
            host: "127.0.0.1".into(),
            port: 8005,
            mount: "/".into(),
            username: "dj".into(),
            stream_id: 1,
            server_url: String::new(),
            poster_path: String::new(),
            bitrate_kbps: 96,
            reconnect_max_retries: None,
        }
    }

    fn ffmpeg(found: bool) -> FfmpegStatus {
        FfmpegStatus {
            found,
            bundled: found,
            path: None,
            version: found.then(|| "ffmpeg version uji".to_string()),
            detail: String::new(),
        }
    }

    fn ctx_ok() -> ReadinessContext {
        ReadinessContext {
            mic_monitoring: true,
            mic_device: Some("Mic Uji".into()),
            mic_format: Some("48000 Hz".into()),
            mic_stalled: false,
            mic_error: None,
            ffmpeg: ffmpeg(true),
            recording_format: RecordingFormat::M4a,
            destinations: vec![DestinationFact::from_destination(
                &dest(Protocol::Icecast),
                true,
            )],
            disk_free_bytes: Some(20 * 1024 * 1024 * 1024),
            disk_folder_problem: None,
            sample_rate: 48000,
            channels: 2,
            internet: Some(InternetProbe {
                target: "127.0.0.1:8005".into(),
                is_destination: true,
                reachable: true,
                latency_ms: Some(12),
                error: None,
            }),
        }
    }

    #[test]
    fn checklist_semua_hijau_dari_fakta_nyata() {
        let items = evaluate_readiness(&ctx_ok());
        assert_eq!(items.len(), 5);
        assert!(items.iter().all(|i| i.state == "ok"), "{items:?}");
        assert_eq!(readiness_summary(&items), "ready");
    }

    #[test]
    fn checklist_gagal_ada_sebab_dan_perbaikan() {
        let mut ctx = ctx_ok();
        ctx.mic_monitoring = false;
        ctx.ffmpeg = ffmpeg(false);
        ctx.destinations = vec![DestinationFact::from_destination(
            &dest(Protocol::Icecast),
            false,
        )];
        ctx.disk_free_bytes = Some(10 * 1024 * 1024);
        ctx.internet = Some(InternetProbe {
            target: "127.0.0.1:8005".into(),
            is_destination: true,
            reachable: false,
            latency_ms: None,
            error: Some("timeout".into()),
        });
        let items = evaluate_readiness(&ctx);
        assert!(items.iter().all(|i| i.state == "fail"), "{items:?}");
        assert!(items.iter().all(|i| i.fix.is_some()), "{items:?}");
        assert_eq!(readiness_summary(&items), "not_ready");
    }

    #[test]
    fn checklist_lokal_saja_peringatan_bukan_gagal() {
        let mut ctx = ctx_ok();
        ctx.recording_format = RecordingFormat::Wav;
        ctx.ffmpeg = ffmpeg(false);
        ctx.destinations = Vec::new();
        ctx.internet = Some(InternetProbe {
            target: "github.com:443".into(),
            is_destination: false,
            reachable: false,
            latency_ms: None,
            error: Some("offline".into()),
        });
        let items = evaluate_readiness(&ctx);
        assert!(!items.iter().any(|i| i.state == "fail"), "{items:?}");
        assert_eq!(readiness_summary(&items), "local_only");
    }

    #[test]
    fn endpoint_rtmp_dan_ipv6_terurai() {
        assert_eq!(
            parse_server_endpoint("rtmp://server.contoh.id/live"),
            Some(("server.contoh.id".into(), 1935))
        );
        assert_eq!(
            parse_server_endpoint("rtmps://dc4-1.rtmp.t.me/s/"),
            Some(("dc4-1.rtmp.t.me".into(), 443))
        );
        assert_eq!(
            parse_server_endpoint("rtmp://[2001:db8::1]:1936/live"),
            Some(("2001:db8::1".into(), 1936))
        );
        assert_eq!(parse_server_endpoint("https://contoh.id/"), None);
        assert_eq!(parse_server_endpoint("rtmp://user@contoh.id/live"), None);
    }

    /// Server palsu sekali pakai: terima satu sambungan, jalankan
    /// penangan, kembalikan port-nya.
    fn fake_server<F>(handler: F) -> u16
    where
        F: FnOnce(TcpStream) + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            if let Ok((stream, _)) = listener.accept() {
                handler(stream);
            }
        });
        port
    }

    #[test]
    fn uji_icecast_terjangkau_kredensial_tidak_dipastikan() {
        let port = fake_server(|mut stream| {
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let _ = stream.write_all(
                b"HTTP/1.0 200 OK\r\nServer: Icecast 2.4\r\nContent-Type: text/html\r\n\r\n",
            );
        });
        let mut d = dest(Protocol::Icecast);
        d.port = port;
        let result = test_destination(&d, true, None);
        assert_eq!(result.state, "unknown");
        assert!(result.reachable);
        assert_eq!(result.credentials, "unverified");
        assert_eq!(result.code, "test_reachable_creds_unverified");
    }

    #[test]
    fn uji_shoutcast_dan_rtmp_jabat_tangan() {
        let port = fake_server(|mut stream| {
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let _ = stream.write_all(b"ICY 200 OK\r\nicy-name: Uji\r\n\r\n");
        });
        let mut d = dest(Protocol::Shoutcast);
        d.port = port;
        let result = test_destination(&d, true, None);
        assert!(result.reachable);
        assert_eq!(result.credentials, "unverified");

        let port = fake_server(|mut stream| {
            let mut buf = [0u8; 1537];
            let mut read = 0;
            while read < buf.len() {
                match stream.read(&mut buf[read..]) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => read += n,
                }
            }
            let mut reply = vec![0u8; 3073];
            reply[0] = 3;
            let _ = stream.write_all(&reply);
        });
        let mut d = dest(Protocol::Rtmp);
        d.server_url = format!("rtmp://127.0.0.1:{port}/live");
        let result = test_destination(&d, true, None);
        assert_eq!(result.code, "test_rtmp_handshake");
        assert_eq!(result.credentials, "unverified");
    }

    #[test]
    fn uji_gagal_jujur_tanpa_rahasia_dan_tidak_terjangkau() {
        let d = dest(Protocol::Icecast);
        let result = test_destination(&d, false, None);
        assert_eq!(result.state, "failed");
        assert_eq!(result.credentials, "missing");

        // Port yang baru ditutup: tidak ada pendengar.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let mut d = dest(Protocol::Icecast);
        d.port = port;
        let result = test_destination(&d, true, None);
        assert_eq!(result.state, "failed");
        assert!(!result.reachable);
        assert_eq!(result.code, "test_unreachable");
    }

    #[test]
    fn uji_tujuan_live_tidak_diganggu_dan_srt_belum_aktif() {
        let d = dest(Protocol::Icecast);
        let result = test_destination(&d, true, Some("live"));
        assert_eq!(result.state, "ok");
        assert_eq!(result.credentials, "verified");

        let mut d = dest(Protocol::Srt);
        d.server_url = "srt://server.contoh.id:9000".into();
        let result = test_destination(&d, true, None);
        assert_eq!(result.state, "unknown");
        assert_eq!(result.code, "test_not_implemented");
    }
}
