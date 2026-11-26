//! 复制成功提示音。
//!
//! 内置音效字节直接 `include_bytes!` 打入二进制；自定义音效保存在
//! `<数据目录>/resources/sounds/copy-custom.<ext>`，设置里只记录文件名。
//!
//! rodio 的 `OutputStream` 是 `!Send` 且必须存活到播放结束，所以每次播放都
//! 新开一条短命线程：建流 → 解码 → 播放 → sink 空了即释放。剪贴板事件频率
//! 远低于音频开销（建流 ~ms 级），不必维护常驻 worker。

use std::{
    fs::{self, File},
    io::{Cursor, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::OnceLock,
    time::{Duration, Instant},
};

use rodio::{buffer::SamplesBuffer, Decoder, OutputStream, Sink, Source};
use serde_json::json;
use symphonia::{
    core::{
        audio::{SampleBuffer, SignalSpec},
        codecs::DecoderOptions,
        errors::Error as SymphoniaError,
        formats::FormatOptions,
        io::{MediaSourceStream, MediaSourceStreamOptions},
        meta::MetadataOptions,
        probe::Hint,
        units,
    },
    default::{get_codecs, get_probe},
};
use tauri::{AppHandle, Manager};

use crate::{
    core::{AppError, Result},
    i18n::{
        self,
        commands::{self, Key},
    },
    settings::SettingsStore,
};

const DEFAULT_COPY_SOUND_ID: &str = "classic";
const CUSTOM_COPY_SOUND_ID: &str = "custom";
const CUSTOM_SOUND_PREFIX: &str = "copy-custom";
const CUSTOM_SOUNDS_DIR: &str = "sounds";
const MAX_CUSTOM_SOUND_BYTES: u64 = 20 * 1024 * 1024;
const MAX_CUSTOM_SOUND_SECS: f64 = 5.0;
/// AAC 编码器会在首尾附加 priming/padding；5.0 秒源转码后可能解出约 5.03 秒。
const AAC_ENCODER_PADDING_SECS: f64 = 0.1;
const FFMPEG_TIMEOUT: Duration = Duration::from_secs(15);

/// 音效 id 与 mp3 字节的静态表。id 必须和前端 `src/constants/copySounds.ts` 一致。
const COPY_SOUNDS: &[(&str, &[u8])] = &[
    ("classic", include_bytes!("../../assets/sounds/copy.mp3")),
    (
        "alert-01",
        include_bytes!("../../assets/sounds/opencode/alert-01.mp3"),
    ),
    (
        "alert-02",
        include_bytes!("../../assets/sounds/opencode/alert-02.mp3"),
    ),
    (
        "alert-03",
        include_bytes!("../../assets/sounds/opencode/alert-03.mp3"),
    ),
    (
        "alert-04",
        include_bytes!("../../assets/sounds/opencode/alert-04.mp3"),
    ),
    (
        "alert-05",
        include_bytes!("../../assets/sounds/opencode/alert-05.mp3"),
    ),
    (
        "alert-06",
        include_bytes!("../../assets/sounds/opencode/alert-06.mp3"),
    ),
    (
        "alert-07",
        include_bytes!("../../assets/sounds/opencode/alert-07.mp3"),
    ),
    (
        "alert-08",
        include_bytes!("../../assets/sounds/opencode/alert-08.mp3"),
    ),
    (
        "alert-09",
        include_bytes!("../../assets/sounds/opencode/alert-09.mp3"),
    ),
    (
        "alert-10",
        include_bytes!("../../assets/sounds/opencode/alert-10.mp3"),
    ),
    (
        "bip-bop-01",
        include_bytes!("../../assets/sounds/opencode/bip-bop-01.mp3"),
    ),
    (
        "bip-bop-02",
        include_bytes!("../../assets/sounds/opencode/bip-bop-02.mp3"),
    ),
    (
        "bip-bop-03",
        include_bytes!("../../assets/sounds/opencode/bip-bop-03.mp3"),
    ),
    (
        "bip-bop-04",
        include_bytes!("../../assets/sounds/opencode/bip-bop-04.mp3"),
    ),
    (
        "bip-bop-05",
        include_bytes!("../../assets/sounds/opencode/bip-bop-05.mp3"),
    ),
    (
        "bip-bop-06",
        include_bytes!("../../assets/sounds/opencode/bip-bop-06.mp3"),
    ),
    (
        "bip-bop-07",
        include_bytes!("../../assets/sounds/opencode/bip-bop-07.mp3"),
    ),
    (
        "bip-bop-08",
        include_bytes!("../../assets/sounds/opencode/bip-bop-08.mp3"),
    ),
    (
        "bip-bop-09",
        include_bytes!("../../assets/sounds/opencode/bip-bop-09.mp3"),
    ),
    (
        "bip-bop-10",
        include_bytes!("../../assets/sounds/opencode/bip-bop-10.mp3"),
    ),
    (
        "nope-01",
        include_bytes!("../../assets/sounds/opencode/nope-01.mp3"),
    ),
    (
        "nope-02",
        include_bytes!("../../assets/sounds/opencode/nope-02.mp3"),
    ),
    (
        "nope-03",
        include_bytes!("../../assets/sounds/opencode/nope-03.mp3"),
    ),
    (
        "nope-04",
        include_bytes!("../../assets/sounds/opencode/nope-04.mp3"),
    ),
    (
        "nope-05",
        include_bytes!("../../assets/sounds/opencode/nope-05.mp3"),
    ),
    (
        "nope-06",
        include_bytes!("../../assets/sounds/opencode/nope-06.mp3"),
    ),
    (
        "nope-07",
        include_bytes!("../../assets/sounds/opencode/nope-07.mp3"),
    ),
    (
        "nope-08",
        include_bytes!("../../assets/sounds/opencode/nope-08.mp3"),
    ),
    (
        "nope-09",
        include_bytes!("../../assets/sounds/opencode/nope-09.mp3"),
    ),
    (
        "nope-10",
        include_bytes!("../../assets/sounds/opencode/nope-10.mp3"),
    ),
    (
        "nope-11",
        include_bytes!("../../assets/sounds/opencode/nope-11.mp3"),
    ),
    (
        "nope-12",
        include_bytes!("../../assets/sounds/opencode/nope-12.mp3"),
    ),
    (
        "staplebops-01",
        include_bytes!("../../assets/sounds/opencode/staplebops-01.mp3"),
    ),
    (
        "staplebops-02",
        include_bytes!("../../assets/sounds/opencode/staplebops-02.mp3"),
    ),
    (
        "staplebops-03",
        include_bytes!("../../assets/sounds/opencode/staplebops-03.mp3"),
    ),
    (
        "staplebops-04",
        include_bytes!("../../assets/sounds/opencode/staplebops-04.mp3"),
    ),
    (
        "staplebops-05",
        include_bytes!("../../assets/sounds/opencode/staplebops-05.mp3"),
    ),
    (
        "staplebops-06",
        include_bytes!("../../assets/sounds/opencode/staplebops-06.mp3"),
    ),
    (
        "staplebops-07",
        include_bytes!("../../assets/sounds/opencode/staplebops-07.mp3"),
    ),
    (
        "yup-01",
        include_bytes!("../../assets/sounds/opencode/yup-01.mp3"),
    ),
    (
        "yup-02",
        include_bytes!("../../assets/sounds/opencode/yup-02.mp3"),
    ),
    (
        "yup-03",
        include_bytes!("../../assets/sounds/opencode/yup-03.mp3"),
    ),
    (
        "yup-04",
        include_bytes!("../../assets/sounds/opencode/yup-04.mp3"),
    ),
    (
        "yup-05",
        include_bytes!("../../assets/sounds/opencode/yup-05.mp3"),
    ),
    (
        "yup-06",
        include_bytes!("../../assets/sounds/opencode/yup-06.mp3"),
    ),
];

/// 若设置启用了 `feedback.copy_sound`，异步播放一次提示音。
/// 失败仅 warn——提示音不应阻断剪贴板入库主流程。
pub fn maybe_play_copy(app: &AppHandle) {
    let settings = match app.try_state::<SettingsStore>() {
        Some(store) => store.snapshot(),
        None => return,
    };
    if !settings.clipboard.feedback.copy_sound {
        return;
    }

    let id = settings.clipboard.feedback.copy_sound_id.as_str();
    let file = settings.clipboard.feedback.copy_sound_file.as_deref();

    match resolve_sound(app, id, file) {
        Ok(data) => spawn_play(data),
        Err(err) => {
            log::warn!("resolve copy sound `{id}` failed: {err}; falling back to classic");
            spawn_play(classic_sound());
        }
    }
}

/// 播放一次复制成功提示音，供偏好设置试听使用。
///
/// `sound_id` 未传时使用当前设置；试听不受总开关影响。
pub fn play_copy_sound(
    app: &AppHandle,
    sound_id: Option<String>,
) -> std::result::Result<(), String> {
    let settings = app.state::<SettingsStore>().snapshot();
    let id = sound_id
        .as_deref()
        .unwrap_or(settings.clipboard.feedback.copy_sound_id.as_str());
    let file = settings.clipboard.feedback.copy_sound_file.as_deref();
    let data = resolve_sound(app, id, file)?;
    spawn_play(data);
    Ok(())
}

/// 导入自定义音频并更新设置。
///
/// 基础格式（mp3/wav/aac/m4a）先原生解码；AAC 失败时若 PATH 中有 ffmpeg
/// 则转码为 AAC-LC m4a，否则拒绝。其他格式必须依赖 ffmpeg 转 AAC-LC m4a。
pub fn import_custom_copy_sound(
    app: &AppHandle,
    source: &Path,
) -> Result<crate::settings::Settings> {
    let metadata =
        fs::metadata(source).map_err(|_| localized_error(app, Key::CopySoundFileMissing))?;
    if !metadata.is_file() {
        return Err(localized_error(app, Key::CopySoundFileMissing));
    }
    if metadata.len() > MAX_CUSTOM_SOUND_BYTES {
        return Err(localized_error(app, Key::CopySoundTooLarge));
    }

    let original_name = source
        .file_name()
        .and_then(|value| value.to_str())
        .filter(|value| !value.is_empty())
        .unwrap_or("custom audio")
        .to_owned();

    let extension = source
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.to_ascii_lowercase())
        .ok_or_else(|| localized_error(app, Key::CopySoundUnsupportedFormat))?;

    let native = native_format(&extension);
    let transcode_only = is_transcode_only_extension(&extension);

    if native.is_none() && !transcode_only {
        return Err(localized_error(app, Key::CopySoundUnsupportedFormat));
    }

    let sounds_dir = custom_sounds_dir(app)?;
    fs::create_dir_all(&sounds_dir)
        .map_err(|err| AppError::Other(anyhow::anyhow!("failed to create sounds dir: {err}")))?;

    if let Some(kind) = native {
        let bytes =
            fs::read(source).map_err(|_| localized_error(app, Key::CopySoundDecodeFailed))?;

        match check_decodable(&bytes, kind) {
            Ok(duration) => {
                if duration > duration_limit(kind) {
                    return Err(localized_error(app, Key::CopySoundTooLong));
                }
                let file_name = write_custom_sound(app, &bytes, &extension)?;
                return update_custom_setting(app, &file_name, &original_name);
            }
            Err(CheckError::TooLong) => {
                return Err(localized_error(app, Key::CopySoundTooLong));
            }
            Err(CheckError::DecodeFailed) if kind.is_aac() => {
                if !ffmpeg_available() {
                    return Err(localized_error(app, Key::CopySoundAacDecodeFailed));
                }
                let converted = transcode_to_aac(app, source, &sounds_dir)?;
                let file_name = write_custom_sound(app, &converted, "m4a")?;
                return update_custom_setting(app, &file_name, &original_name);
            }
            Err(CheckError::DecodeFailed) => {
                return Err(localized_error(app, Key::CopySoundDecodeFailed));
            }
        }
    }

    if !ffmpeg_available() {
        return Err(localized_error(app, Key::CopySoundFfmpegRequired));
    }

    let converted = transcode_to_aac(app, source, &sounds_dir)?;
    let file_name = write_custom_sound(app, &converted, "m4a")?;
    update_custom_setting(app, &file_name, &original_name)
}

fn default_sound_bytes() -> &'static [u8] {
    COPY_SOUNDS
        .iter()
        .find(|(id, _)| *id == DEFAULT_COPY_SOUND_ID)
        .map(|(_, bytes)| *bytes)
        .expect("classic copy sound is embedded")
}

fn classic_sound() -> SoundData {
    SoundData {
        bytes: default_sound_bytes().to_vec(),
        format: NativeFormat::Mp3,
    }
}

fn builtin_sound(id: &str) -> Option<SoundData> {
    COPY_SOUNDS
        .iter()
        .find(|(candidate, _)| *candidate == id)
        .map(|(_, bytes)| SoundData {
            bytes: bytes.to_vec(),
            format: NativeFormat::Mp3,
        })
}

fn resolve_sound(
    app: &AppHandle,
    id: &str,
    file: Option<&str>,
) -> std::result::Result<SoundData, String> {
    if id == CUSTOM_COPY_SOUND_ID {
        let file = file.ok_or_else(|| "custom sound file is not configured".to_owned())?;
        let path = custom_sound_path(app, file)
            .ok_or_else(|| "custom sound file name is invalid".to_owned())?;
        let extension = Path::new(file)
            .extension()
            .and_then(|value| value.to_str())
            .map(|value| value.to_ascii_lowercase())
            .ok_or_else(|| "custom sound file has no extension".to_owned())?;
        let format = native_format(&extension)
            .ok_or_else(|| format!("unsupported custom sound extension: {extension}"))?;
        let bytes = fs::read(path).map_err(|err| format!("read custom sound failed: {err}"))?;
        return Ok(SoundData { bytes, format });
    }

    builtin_sound(id).ok_or_else(|| format!("unknown copy sound id: {id}"))
}

fn custom_sound_path(app: &AppHandle, file_name: &str) -> Option<PathBuf> {
    custom_sound_path_from_dir(&custom_sounds_dir(app).ok()?, file_name)
}

fn custom_sound_path_from_dir(dir: &Path, file_name: &str) -> Option<PathBuf> {
    let path = Path::new(file_name);
    if path.components().count() != 1 {
        return None;
    }
    let name = path.file_name()?.to_str()?;
    if name.is_empty() || name == "." || name == ".." {
        return None;
    }
    Some(dir.join(name))
}

fn custom_sounds_dir(app: &AppHandle) -> Result<PathBuf> {
    Ok(crate::core::paths::resources_dir(app)?.join(CUSTOM_SOUNDS_DIR))
}

fn update_custom_setting(
    app: &AppHandle,
    file_name: &str,
    original_name: &str,
) -> Result<crate::settings::Settings> {
    app.state::<SettingsStore>().update(json!({
        "clipboard": {
            "feedback": {
                "copySoundId": CUSTOM_COPY_SOUND_ID,
                "copySoundFile": file_name,
                "copySoundName": original_name,
            }
        }
    }))
}

fn localized_error(app: &AppHandle, key: Key) -> AppError {
    AppError::Clipboard(commands::label(i18n::current_language(app), key).to_owned())
}

fn spawn_play(data: SoundData) {
    std::thread::Builder::new()
        .name("copy-sound".into())
        .spawn(move || {
            if let Err(err) = play_blocking(data) {
                log::warn!("play copy sound failed: {err}");
            }
        })
        .ok();
}

fn play_blocking(data: SoundData) -> std::result::Result<(), String> {
    let (_stream, handle) = OutputStream::try_default().map_err(|err| err.to_string())?;
    let sink = Sink::try_new(&handle).map_err(|err| err.to_string())?;

    if data.format == NativeFormat::AacMp4 {
        let (channels, sample_rate, samples) =
            decode_m4a(data.bytes).map_err(|err| format!("decode m4a failed: {err:?}"))?;
        sink.append(SamplesBuffer::new(channels, sample_rate, samples));
    } else {
        let source = decoder_for(data.bytes, data.format).map_err(|err| err.to_string())?;
        sink.append(source);
    }

    sink.sleep_until_end();
    Ok(())
}

fn decoder_for(
    bytes: Vec<u8>,
    format: NativeFormat,
) -> std::result::Result<Decoder<Cursor<Vec<u8>>>, rodio::decoder::DecoderError> {
    let cursor = Cursor::new(bytes);

    match format {
        NativeFormat::Mp3 => Decoder::new_mp3(cursor),
        NativeFormat::Wav => Decoder::new_wav(cursor),
        NativeFormat::AacAdts => Decoder::new_aac(cursor),
        NativeFormat::AacMp4 => unreachable!("m4a is decoded by decode_m4a"),
    }
}

/// rodio 的 Symphonia 封装对不可 seek 的 MP4 源会 panic（其 `byte_len` 固定为
/// `None`，isomp4 初始化触发 SeekError 后走了 `unreachable!`）。这里直接用
/// Symphonia 解码并传入完整的 `Cursor<Vec<u8>>`（提供 byte_len），把 5 秒以内的
/// 样本一次性转为 PCM 后交给 rodio 播放。
fn decode_m4a(bytes: Vec<u8>) -> std::result::Result<(u16, u32, Vec<i16>), CheckError> {
    let mss = MediaSourceStream::new(
        Box::new(Cursor::new(bytes)),
        MediaSourceStreamOptions::default(),
    );
    let mut hint = Hint::new();
    hint.with_extension("m4a");

    let probed = get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions {
                enable_gapless: true,
                ..Default::default()
            },
            &MetadataOptions::default(),
        )
        .map_err(|_| CheckError::DecodeFailed)?;
    let mut format = probed.format;
    let track = format.default_track().ok_or(CheckError::DecodeFailed)?;
    let track_id = track.id;
    let codec_params = track.codec_params.clone();
    let mut decoder = get_codecs()
        .make(&codec_params, &DecoderOptions::default())
        .map_err(|_| CheckError::DecodeFailed)?;

    let mut spec: Option<SignalSpec> = None;
    let mut max_samples = u64::MAX;
    let mut samples = Vec::new();

    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(SymphoniaError::IoError(_)) => break,
            Err(_) => return Err(CheckError::DecodeFailed),
        };
        if packet.track_id() != track_id {
            continue;
        }

        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(_) => return Err(CheckError::DecodeFailed),
        };
        let packet_spec = *decoded.spec();
        let spec = *spec.get_or_insert(packet_spec);
        if max_samples == u64::MAX {
            max_samples = ((MAX_CUSTOM_SOUND_SECS + 1.0)
                * f64::from(spec.channels.count() as u16)
                * f64::from(spec.rate)) as u64;
        }

        let duration = units::Duration::from(decoded.capacity() as u64);
        let mut buffer = SampleBuffer::<i16>::new(duration, packet_spec);
        buffer.copy_interleaved_ref(decoded);
        samples.extend_from_slice(buffer.samples());

        if samples.len() as u64 > max_samples {
            return Err(CheckError::TooLong);
        }
    }

    let spec = spec.ok_or(CheckError::DecodeFailed)?;
    if samples.is_empty() {
        return Err(CheckError::DecodeFailed);
    }

    let channels = spec.channels.count() as u16;
    if channels == 0 || spec.rate == 0 {
        return Err(CheckError::DecodeFailed);
    }

    Ok((channels, spec.rate, samples))
}

struct SoundData {
    bytes: Vec<u8>,
    format: NativeFormat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NativeFormat {
    Mp3,
    Wav,
    AacAdts,
    AacMp4,
}

impl NativeFormat {
    fn is_aac(self) -> bool {
        matches!(self, Self::AacAdts | Self::AacMp4)
    }
}

fn duration_limit(format: NativeFormat) -> f64 {
    if format.is_aac() {
        MAX_CUSTOM_SOUND_SECS + AAC_ENCODER_PADDING_SECS
    } else {
        MAX_CUSTOM_SOUND_SECS
    }
}

fn native_format(extension: &str) -> Option<NativeFormat> {
    match extension {
        "mp3" => Some(NativeFormat::Mp3),
        "wav" | "wave" => Some(NativeFormat::Wav),
        "aac" => Some(NativeFormat::AacAdts),
        "m4a" => Some(NativeFormat::AacMp4),
        _ => None,
    }
}

fn is_transcode_only_extension(extension: &str) -> bool {
    matches!(
        extension,
        "flac" | "ogg" | "oga" | "opus" | "aiff" | "aif" | "wma"
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CheckError {
    DecodeFailed,
    TooLong,
}

/// 解码校验：至少解出音频样本，且累计时长不超过 5 秒。
///
/// 普通格式走 rodio 解码器，只验证文件头 + 首批 packet（后续 packet 解码失败
/// 时 rodio 会静默结束）；M4A 走 `decode_m4a` 完整解码，以便同时规避 rodio
/// 对不可 seek MP4 源的 `unreachable!` panic。
fn check_decodable(bytes: &[u8], format: NativeFormat) -> std::result::Result<f64, CheckError> {
    if format == NativeFormat::AacMp4 {
        let (channels, sample_rate, samples) = decode_m4a(bytes.to_vec())?;
        if channels == 0 || sample_rate == 0 {
            return Err(CheckError::DecodeFailed);
        }
        let duration = samples.len() as f64 / (f64::from(channels) * f64::from(sample_rate));
        if duration > duration_limit(format) {
            return Err(CheckError::TooLong);
        }
        return Ok(duration);
    }

    let decoder = decoder_for(bytes.to_vec(), format).map_err(|_| CheckError::DecodeFailed)?;
    let channels = u64::from(decoder.channels());
    let sample_rate = u64::from(decoder.sample_rate());
    if channels == 0 || sample_rate == 0 {
        return Err(CheckError::DecodeFailed);
    }

    let max_samples = ((MAX_CUSTOM_SOUND_SECS + 1.0) * channels as f64 * sample_rate as f64) as u64;
    let mut samples = 0u64;

    for _sample in decoder {
        samples += 1;
        if samples > max_samples {
            return Err(CheckError::TooLong);
        }
    }

    if samples == 0 {
        return Err(CheckError::DecodeFailed);
    }

    Ok(samples as f64 / (channels as f64 * sample_rate as f64))
}

fn write_custom_sound(app: &AppHandle, bytes: &[u8], extension: &str) -> Result<String> {
    let dir = custom_sounds_dir(app)?;
    fs::create_dir_all(&dir)
        .map_err(|err| AppError::Other(anyhow::anyhow!("failed to create sounds dir: {err}")))?;

    let file_name = format!("{CUSTOM_SOUND_PREFIX}.{extension}");
    let final_path = dir.join(&file_name);

    let mut temp = tempfile::NamedTempFile::new_in(&dir)
        .map_err(|err| AppError::Other(anyhow::anyhow!("create sound temp file failed: {err}")))?;
    temp.write_all(bytes)
        .map_err(|err| AppError::Other(anyhow::anyhow!("write sound temp file failed: {err}")))?;
    temp.as_file()
        .sync_all()
        .map_err(|err| AppError::Other(anyhow::anyhow!("flush sound temp file failed: {err}")))?;

    if final_path.exists() {
        fs::remove_file(&final_path).map_err(|err| {
            AppError::Other(anyhow::anyhow!("replace old custom sound failed: {err}"))
        })?;
    }
    temp.persist(&final_path).map_err(|err| {
        AppError::Other(anyhow::anyhow!(
            "persist custom sound failed: {}",
            err.error
        ))
    })?;

    cleanup_old_custom_sounds(&dir, &file_name);

    Ok(file_name)
}

fn cleanup_old_custom_sounds(dir: &Path, keep: &str) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if name == keep || !name.starts_with("copy-custom.") {
            continue;
        }
        if let Err(err) = fs::remove_file(entry.path()) {
            log::warn!("remove old custom sound `{name}` failed: {err}");
        }
    }
}

fn transcode_to_aac(app: &AppHandle, source: &Path, dir: &Path) -> Result<Vec<u8>> {
    let temp_dir = tempfile::Builder::new()
        .prefix("copy-sound-")
        .tempdir_in(dir)
        .map_err(|err| AppError::Other(anyhow::anyhow!("create transcode dir failed: {err}")))?;
    let output = temp_dir.path().join("converted.m4a");
    let log_path = temp_dir.path().join("ffmpeg.log");

    run_ffmpeg(source, &output, &log_path)
        .map_err(|_| localized_error(app, Key::CopySoundFfmpegFailed))?;

    let bytes = fs::read(&output).map_err(|_| localized_error(app, Key::CopySoundFfmpegFailed))?;

    match check_decodable(&bytes, NativeFormat::AacMp4) {
        Ok(duration) if duration <= duration_limit(NativeFormat::AacMp4) => Ok(bytes),
        Ok(_) | Err(CheckError::TooLong) => Err(localized_error(app, Key::CopySoundTooLong)),
        Err(CheckError::DecodeFailed) => Err(localized_error(app, Key::CopySoundFfmpegFailed)),
    }
}

fn run_ffmpeg(input: &Path, output: &Path, log_path: &Path) -> std::result::Result<(), String> {
    let log = File::create(log_path).map_err(|err| format!("create ffmpeg log failed: {err}"))?;

    let mut command = ffmpeg_command();
    command
        .arg("-nostdin")
        .arg("-y")
        .arg("-i")
        .arg(input)
        .arg("-vn")
        .arg("-map")
        .arg("0:a:0")
        .arg("-c:a")
        .arg("aac")
        .arg("-profile:a")
        .arg("aac_low")
        .arg("-b:a")
        .arg("128k")
        .arg("-ac")
        .arg("2")
        .arg("-ar")
        .arg("44100")
        .arg("-movflags")
        .arg("+faststart")
        .arg(output)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(log));

    let mut child = command
        .spawn()
        .map_err(|err| format!("spawn ffmpeg failed: {err}"))?;

    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => {
                log_ffmpeg_failure(log_path);
                return Err("ffmpeg exited unsuccessfully".to_owned());
            }
            Ok(None) if started.elapsed() >= FFMPEG_TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("ffmpeg timed out".to_owned());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(err) => return Err(format!("wait ffmpeg failed: {err}")),
        }
    }

    if !output
        .metadata()
        .map(|meta| meta.len() > 0)
        .unwrap_or(false)
    {
        log_ffmpeg_failure(log_path);
        return Err("ffmpeg produced no output".to_owned());
    }

    Ok(())
}

fn log_ffmpeg_failure(log_path: &Path) {
    let tail = fs::read_to_string(log_path)
        .map(|content| {
            let mut tail: Vec<&str> = content.lines().rev().take(8).collect();
            tail.reverse();
            tail.join("\n")
        })
        .unwrap_or_default();
    log::warn!("ffmpeg failed: {tail}");
}

fn ffmpeg_command() -> Command {
    let mut command = Command::new("ffmpeg");

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW：避免 GUI 应用每次转码都弹出控制台窗口。
        command.creation_flags(0x0800_0000);
    }

    command
}

fn ffmpeg_available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();

    *AVAILABLE.get_or_init(|| {
        ffmpeg_command()
            .arg("-version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_sounds_are_unique() {
        assert_eq!(COPY_SOUNDS.len(), 46);
        let mut ids: Vec<&str> = COPY_SOUNDS.iter().map(|(id, _)| *id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), COPY_SOUNDS.len());
        assert!(COPY_SOUNDS
            .iter()
            .any(|(id, _)| *id == DEFAULT_COPY_SOUND_ID));
    }

    #[test]
    fn bundled_sounds_decode() {
        for (id, bytes) in COPY_SOUNDS {
            let decoder = Decoder::new_mp3(Cursor::new(bytes.to_vec()))
                .unwrap_or_else(|err| panic!("decode `{id}` failed: {err}"));
            assert!(
                decoder.into_iter().next().is_some(),
                "`{id}` has no samples"
            );
        }
    }

    #[test]
    fn classic_sound_is_within_limit() {
        let duration =
            check_decodable(default_sound_bytes(), NativeFormat::Mp3).expect("classic decodes");
        assert!(duration <= MAX_CUSTOM_SOUND_SECS);
    }

    #[test]
    fn custom_file_name_must_be_single_component() {
        let app_dir = Path::new("/tmp/ecopaste-sounds");
        assert_eq!(
            custom_sound_path_from_dir(app_dir, "copy-custom.mp3"),
            Some(app_dir.join("copy-custom.mp3"))
        );
        assert_eq!(
            custom_sound_path_from_dir(app_dir, "../copy-custom.mp3"),
            None
        );
        assert_eq!(
            custom_sound_path_from_dir(app_dir, "nested/copy-custom.mp3"),
            None
        );
        assert_eq!(custom_sound_path_from_dir(app_dir, ".."), None);
    }

    #[test]
    fn native_adts_aac_fixture_decodes() {
        let bytes = include_bytes!("../../tests/fixtures/copy-sound-adts.aac");
        let duration = check_decodable(bytes, NativeFormat::AacAdts).expect("ADTS AAC decodes");
        assert!(duration > 0.0 && duration <= MAX_CUSTOM_SOUND_SECS);
    }

    #[test]
    fn native_m4a_fixture_decodes() {
        let bytes = include_bytes!("../../tests/fixtures/copy-sound-aac.m4a");
        let duration = check_decodable(bytes, NativeFormat::AacMp4).expect("M4A AAC decodes");
        assert!(duration > 0.0 && duration <= MAX_CUSTOM_SOUND_SECS);
    }

    #[test]
    fn native_m4a_five_seconds_is_accepted() {
        let bytes = include_bytes!("../../tests/fixtures/copy-sound-5s.m4a");
        let duration = check_decodable(bytes, NativeFormat::AacMp4).expect("5s M4A decodes");
        assert!(
            duration <= duration_limit(NativeFormat::AacMp4),
            "duration={duration}"
        );
    }

    #[test]
    fn native_and_transcode_extensions_are_classified() {
        assert_eq!(native_format("mp3"), Some(NativeFormat::Mp3));
        assert_eq!(native_format("wav"), Some(NativeFormat::Wav));
        assert_eq!(native_format("aac"), Some(NativeFormat::AacAdts));
        assert_eq!(native_format("m4a"), Some(NativeFormat::AacMp4));
        assert!(is_transcode_only_extension("flac"));
        assert!(is_transcode_only_extension("ogg"));
        assert!(!is_transcode_only_extension("mp3"));
    }
}
