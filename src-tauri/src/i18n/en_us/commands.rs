use crate::i18n::keys::CommandKey as Key;

/// 返回美式英文 Tauri 命令错误根因文案。
pub fn label(key: Key) -> &'static str {
    match key {
        Key::DragSourceFilesMissing => "The dragged source files no longer exist",
        Key::DragImageMissing => "The image file no longer exists",
        Key::DragTextEmpty => "Text content is empty",
        Key::ExternalUrlUnsupported => "Only links starting with http or https can be opened",
        Key::PasteAccessibilityDenied => {
            "Accessibility permission is not granted; the content has been copied to the clipboard, please paste manually"
        }
        Key::PasteTargetUnavailable => {
            if cfg!(target_os = "windows") {
                "Windows could not focus the destination or send the paste keys. The content is copied; select the destination and paste manually. If the destination runs as administrator, check the apps' permission levels"
            } else {
                "The destination app could not receive keyboard focus. The content is copied; select the destination and paste manually, or reopen EcoPaste from that app"
            }
        }
        Key::CopySoundUnsupportedFormat => {
            "Unsupported audio format; base support is mp3, wav, aac, and m4a"
        }
        Key::CopySoundTooLarge => "Audio files must be 20 MB or smaller",
        Key::CopySoundTooLong => "Audio must be 5 seconds or shorter",
        Key::CopySoundDecodeFailed => "Could not decode this audio file; try another file",
        Key::CopySoundAacDecodeFailed => {
            "This AAC file could not be decoded and ffmpeg was not found; use an AAC-LC file, or install ffmpeg and add it to PATH"
        }
        Key::CopySoundFfmpegRequired => {
            "This audio format requires ffmpeg; install ffmpeg and add it to PATH, or use mp3, wav, aac, or m4a"
        }
        Key::CopySoundFfmpegFailed => "ffmpeg could not transcode this audio; try another file",
        Key::CopySoundFileMissing => "The custom sound file is missing; choose it again",
        Key::CopySoundPlayFailed => {
            "Could not play this sound; choose another effect or custom audio file"
        }
    }
}
