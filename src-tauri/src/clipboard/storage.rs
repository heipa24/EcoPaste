//! 图片存储：托管副本按内容哈希分片落盘，用户本地图片只引用路径、不复制。
//!
//! 托管目录布局（`content` 存文件名 `<hash>.png`，分片目录由文件名推导，不入库）：
//! ```text
//! <app_local_data>/resources/clipboard-images/
//!   origin/<hash[..2]>/<hash>.png       原图（PNG），复制时落盘
//!   thumbnails/<hash[..2]>/<hash>.png   缩略图（PNG，最长边 <= THUMBNAIL_MAX），首次预览时按需生成
//! ```
//! 文件名取「PNG 字节的 blake3」：同一张图重复复制 → 同字节 → 同文件名，落盘幂等。
//! 按 hash 前 2 位 hex 分 256 个子目录，避免重度使用下单目录文件爆量。
//!
//! 外部引用（`content` 存绝对路径）不落原图：缩略图仍缓存到 `thumbnails/`，
//! 缓存键取「路径串的 blake3」，源文件 mtime 更新时重建；删除记录只删缓存，绝不删用户文件。
//!
//! 缩略图的解码/缩放/编码不在复制热路径上——`store` 只写原图，缩略图由
//! [`ImageStore::ensure_thumbnail`] 在前端首次取图时懒生成并缓存。

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use anyhow::Context;
use blake3::Hasher;
use clipboard_rs::common::{RustImage, RustImageData};
use tauri::AppHandle;

use super::payload::ImagePayload;
use crate::core::{AppError, Result};

/// 缩略图最长边像素。仅用于列表预览，够清晰即可。
const THUMBNAIL_MAX: u32 = 300;

/// 剪贴板图片目录名，挂在 `core::paths::resources_dir` 下（与 `app-icons` 并列）。
const IMAGES_DIR: &str = "clipboard-images";
const ORIGIN_DIR: &str = "origin";
const THUMBNAILS_DIR: &str = "thumbnails";

/// 一条 image 记录的图片来源。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageRef {
    /// 托管副本：`content` = `<hash>.png`，原图在 `origin/` 下。
    Managed(String),
    /// 用户本地文件：`content` = 绝对路径，应用不复制、不删除。
    External(PathBuf),
}

impl ImageRef {
    /// 按 `content` 形态判定来源：绝对路径视为外部文件，其余沿用托管文件名的历史语义。
    pub fn parse(content: &str) -> Self {
        let path = Path::new(content);
        if path.is_absolute() {
            Self::External(path.to_path_buf())
        } else {
            Self::Managed(content.to_owned())
        }
    }
}

/// 校验托管图片文件名：必须是 `<hash>.png` 形式的纯文件名，
/// 拒绝空串 / 路径分隔符 / `..`，避免 `content` 被构造成越界路径。
pub fn validate_image_file_name(file_name: &str) -> Result<()> {
    let invalid = file_name.is_empty()
        || file_name.contains('/')
        || file_name.contains('\\')
        || file_name.contains("..")
        || !file_name.ends_with(".png");

    if invalid {
        return Err(AppError::Clipboard(format!(
            "invalid image file name: {file_name:?}"
        )));
    }

    Ok(())
}

/// 可直接引用路径的图片格式：当前解码链路只启用 png / jpeg，
/// 其余扩展名即使剪贴板带路径也回落到位图落盘，避免缩略图/写回解码失败。
pub fn is_referenceable_image_path(path: &str) -> bool {
    let Some(ext) = Path::new(path).extension().and_then(|ext| ext.to_str()) else {
        return false;
    };

    matches!(ext.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg")
}

/// 外部图片的缩略图缓存键：路径串的 blake3 + `.png`。
/// 与托管文件名的区别是它只是缓存名，不对应任何原图文件。
pub fn external_thumbnail_key(path: &Path) -> String {
    format!("{}.png", blake3_hex(path.to_string_lossy().as_bytes()))
}

/// 一次图片落盘的结果，交给 ingest 写入 `ClipboardItem`。
pub struct StoredImage {
    /// 入库 `content`：图片文件名 `<hash>.png`（不含分片目录）。
    pub file_name: String,
    /// 去重指纹来源：PNG 字节的 blake3（十六进制）。
    #[allow(dead_code)]
    pub content_digest: String,
    pub width: i64,
    pub height: i64,
    /// 原图字节数。
    pub size: i64,
}

/// 图片存储器：持有 app data 下的 `resources/clipboard-images` 根目录。
/// 放入 Tauri `State`，监听线程与命令共用。
#[derive(Clone)]
pub struct ImageStore {
    images_root: Arc<RwLock<PathBuf>>,
}

impl ImageStore {
    /// 从 `AppHandle` 解析 `<app_local_data>/resources/clipboard-images` 作为根。
    pub fn new(app: &AppHandle) -> Result<Self> {
        let images_root = crate::core::paths::resources_dir(app)?.join(IMAGES_DIR);
        Ok(Self {
            images_root: Arc::new(RwLock::new(images_root)),
        })
    }

    #[cfg(test)]
    pub(crate) fn for_test(images_root: PathBuf) -> Self {
        Self {
            images_root: Arc::new(RwLock::new(images_root)),
        }
    }

    /// 重新绑定到当前真实数据根；数据目录热迁移后由存储命令调用。
    pub fn rebase(&self, app: &AppHandle) -> Result<()> {
        let next = crate::core::paths::resources_dir(app)?.join(IMAGES_DIR);
        *self
            .images_root
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = next;
        Ok(())
    }

    /// 落盘原图，返回 [`StoredImage`]。已存在的文件跳过写入（幂等）。
    ///
    /// 缩略图**不在此生成**——它已移出复制热路径，改由 [`Self::ensure_thumbnail`] 在
    /// 前端首次预览时按需生成并缓存。复制路径只做「哈希 + 写原图」，避免大图编解码卡顿。
    pub fn store(&self, image: &ImagePayload) -> Result<StoredImage> {
        let content_digest = blake3_hex(&image.bytes);
        let file_name = format!("{content_digest}.png");

        let origin_path = self.shard_path(ORIGIN_DIR, &content_digest, &file_name);
        write_if_absent(&origin_path, &image.bytes)?;

        Ok(StoredImage {
            file_name,
            content_digest,
            width: i64::from(image.width),
            height: i64::from(image.height),
            size: image.bytes.len() as i64,
        })
    }

    /// 确保缩略图存在并返回其绝对路径：已存在直接返回；否则读原图 → 解码 → 缩放 → 编码 PNG → 落盘。
    ///
    /// 供 `get_clipboard_image_path(thumbnail=true)` 调用。把生成放在「读」而非「写」侧，
    /// 既将解码/编码移出复制热路径，又因「返回前文件已确保存在」天然避免前端加载到半成品文件。
    pub fn ensure_thumbnail(&self, file_name: &str) -> Result<PathBuf> {
        let thumb_path = self.thumbnail_path(file_name);
        if thumb_path.exists() {
            return Ok(thumb_path);
        }

        let origin_path = self.origin_path(file_name);
        let origin_bytes = std::fs::read(&origin_path)
            .with_context(|| format!("failed to read origin image {origin_path:?}"))?;
        let thumb_bytes = encode_thumbnail(&origin_bytes)?;
        write_if_absent(&thumb_path, &thumb_bytes)?;
        Ok(thumb_path)
    }

    /// 解析原图可读路径：托管取 `origin/` 下的副本；外部直接返回用户文件路径。
    /// 不做存在性校验，调用方按需自行判断（缺失时给出用户可读错误 / 占位）。
    pub fn image_path(&self, image: &ImageRef) -> PathBuf {
        match image {
            ImageRef::Managed(file_name) => self.origin_path(file_name),
            ImageRef::External(path) => path.clone(),
        }
    }

    /// 解析缩略图缓存路径：托管沿用文件名分片；外部按路径哈希生成缓存名。
    pub fn thumbnail_path_for(&self, image: &ImageRef) -> PathBuf {
        match image {
            ImageRef::Managed(file_name) => self.thumbnail_path(file_name),
            ImageRef::External(path) => {
                let key = external_thumbnail_key(path);
                self.shard_path(THUMBNAILS_DIR, &key, &key)
            }
        }
    }

    /// 确保缩略图存在并返回其绝对路径。托管与外部走同一套「读取 → 缩放 → 编码 → 落盘」，
    /// 区别只在源路径与缓存键；外部文件 mtime 更新时重建缓存。
    pub fn ensure_thumbnail_for(&self, image: &ImageRef) -> Result<PathBuf> {
        match image {
            ImageRef::Managed(file_name) => self.ensure_thumbnail(file_name),
            ImageRef::External(path) => self.ensure_external_thumbnail(path),
        }
    }

    /// 外部图片缩略图：源文件更新（mtime 晚于缓存）时重新生成，避免显示旧图。
    fn ensure_external_thumbnail(&self, source: &Path) -> Result<PathBuf> {
        let key = external_thumbnail_key(source);
        let thumb_path = self.shard_path(THUMBNAILS_DIR, &key, &key);
        if thumbnail_is_fresh(&thumb_path, source) {
            return Ok(thumb_path);
        }

        let bytes = std::fs::read(source)
            .with_context(|| format!("failed to read external image {source:?}"))?;
        let thumb_bytes = encode_thumbnail(&bytes)?;
        write_replace(&thumb_path, &thumb_bytes)?;
        Ok(thumb_path)
    }

    /// 缩略图是否需要重建：托管副本内容不变恒 `false`；外部引用按源文件 mtime 判断。
    pub fn thumbnail_needs_refresh(&self, image: &ImageRef) -> bool {
        match image {
            ImageRef::Managed(_) => false,
            ImageRef::External(path) => !thumbnail_is_fresh(&self.thumbnail_path_for(image), path),
        }
    }

    /// 删除一条图片记录对应的应用侧文件：
    /// 托管删原图 + 缩略图；外部只删缩略图缓存，绝不触碰用户文件。
    pub fn remove_ref(&self, image: &ImageRef) -> Result<()> {
        match image {
            ImageRef::Managed(file_name) => self.remove(file_name),
            ImageRef::External(path) => {
                let key = external_thumbnail_key(path);
                let thumb = self.shard_path(THUMBNAILS_DIR, &key, &key);
                remove_if_present(&thumb)?;
                remove_dir_if_empty(thumb.parent());
                Ok(())
            }
        }
    }

    /// 删除一张图片的原图与缩略图。缩略图懒生成、可能不存在，缺失文件视作成功（幂等）。
    /// 删后顺手清理变空的分片目录（`origin/<ab>`、`thumbnails/<ab>`）。
    ///
    /// 调用前提：托管 image 行按 PNG 字节哈希去重、落盘文件名即字节哈希，故至多一行引用该文件；
    /// 外部引用记录不走本函数（[`Self::remove_ref`] 只删它们的缩略图缓存）。
    /// 其余 IO 错误上抛由调用方记日志。
    pub fn remove(&self, file_name: &str) -> Result<()> {
        let origin = self.origin_path(file_name);
        let thumb = self.thumbnail_path(file_name);
        remove_if_present(&origin)?;
        remove_if_present(&thumb)?;
        // 分片目录可能被同前缀的其他图共享，非空时保留——remove_dir 只删空目录，
        // 非空 / 不存在都返回 Err，一并忽略；目录清理是尽力而为，不影响删图结果。
        remove_dir_if_empty(origin.parent());
        remove_dir_if_empty(thumb.parent());
        Ok(())
    }

    /// 由文件名解析原图绝对路径（分片目录从文件名前 2 位推导）。供写回/粘贴使用。
    pub fn origin_path(&self, file_name: &str) -> PathBuf {
        self.shard_path(ORIGIN_DIR, shard_key(file_name), file_name)
    }

    /// 由文件名解析缩略图绝对路径。供前端预览取图。
    pub fn thumbnail_path(&self, file_name: &str) -> PathBuf {
        self.shard_path(THUMBNAILS_DIR, shard_key(file_name), file_name)
    }

    fn shard_path(&self, kind_dir: &str, shard_src: &str, file_name: &str) -> PathBuf {
        self.images_root()
            .join(kind_dir)
            .join(shard_dir(shard_src))
            .join(file_name)
    }

    fn images_root(&self) -> PathBuf {
        self.images_root
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

/// 分片子目录名：取来源串前 2 个字符（hash 恒为 hex，必有 2 位）；
/// 异常短串兜底为 `00`，保证始终有一层分片。
fn shard_dir(src: &str) -> &str {
    if src.len() >= 2 {
        &src[..2]
    } else {
        "00"
    }
}

/// 从文件名 `<hash>.png` 取分片来源（即 hash 本身）。
fn shard_key(file_name: &str) -> &str {
    file_name.split('.').next().unwrap_or(file_name)
}

fn blake3_hex(bytes: &[u8]) -> String {
    let mut hasher = Hasher::new();
    hasher.update(bytes);
    hasher.finalize().to_hex().to_string()
}

/// 缩略图是否仍比源文件新：缓存缺失或 mtime 无法读取时视为过期，交给调用方重建。
fn thumbnail_is_fresh(thumb: &Path, source: &Path) -> bool {
    let (Ok(thumb_meta), Ok(source_meta)) = (std::fs::metadata(thumb), std::fs::metadata(source))
    else {
        return false;
    };
    match (thumb_meta.modified(), source_meta.modified()) {
        (Ok(thumb_at), Ok(source_at)) => thumb_at >= source_at,
        _ => false,
    }
}

/// 写文件（自动建分片目录）；目标已存在则跳过，保证幂等且不重复 IO。
fn write_if_absent(path: &Path, bytes: &[u8]) -> Result<()> {
    if path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create image dir {parent:?}"))?;
    }
    std::fs::write(path, bytes).with_context(|| format!("failed to write image {path:?}"))?;
    Ok(())
}

/// 覆盖写入文件（自动建分片目录）：外部图片源文件更新时，旧缩略图必须被替换。
fn write_replace(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create image dir {parent:?}"))?;
    }
    std::fs::write(path, bytes).with_context(|| format!("failed to write image {path:?}"))?;
    Ok(())
}

/// 删文件；文件不存在时静默成功（幂等），其余 IO 错误上抛。
fn remove_if_present(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(AppError::from(
            anyhow::Error::new(err).context(format!("failed to remove image {path:?}")),
        )),
    }
}

/// 尽力删除空目录：`remove_dir` 仅在目录为空时成功，非空（仍有同分片的其他图）/
/// 不存在都返回 `Err`，一律忽略——目录清理不影响删图结果，无需上抛。
fn remove_dir_if_empty(dir: Option<&Path>) {
    if let Some(dir) = dir {
        let _ = std::fs::remove_dir(dir);
    }
}

/// 把原图 PNG 字节解码 → 生成缩略图（最长边 <= [`THUMBNAIL_MAX`]，保持比例）→ 重新编码 PNG。
fn encode_thumbnail(png_bytes: &[u8]) -> Result<Vec<u8>> {
    let image = RustImageData::from_bytes(png_bytes).map_err(clip_err)?;
    let thumb = image
        .thumbnail(THUMBNAIL_MAX, THUMBNAIL_MAX)
        .map_err(clip_err)?;
    Ok(thumb.to_png().map_err(clip_err)?.get_bytes().to_vec())
}

fn clip_err<E: std::fmt::Display>(err: E) -> AppError {
    AppError::Clipboard(err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 用 image crate 生成一张纯色 PNG 作测试输入。
    fn sample_png(w: u32, h: u32) -> Vec<u8> {
        use std::io::Cursor;
        let buf = image::RgbaImage::from_pixel(w, h, image::Rgba([10, 20, 30, 255]));
        let mut out = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(buf)
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    fn temp_store() -> (tempdir_guard::TempDir, ImageStore) {
        let dir = tempdir_guard::TempDir::new();
        let store = ImageStore::for_test(dir.path().join("resources").join("clipboard-images"));
        (dir, store)
    }

    #[test]
    fn stores_origin_under_hash_shard_without_thumbnail() {
        let (_dir, store) = temp_store();
        let payload = ImagePayload {
            bytes: sample_png(64, 48),
            width: 64,
            height: 48,
            source_path: None,
        };

        let stored = store.store(&payload).unwrap();
        assert!(stored.file_name.ends_with(".png"));
        assert_eq!(stored.file_name, format!("{}.png", stored.content_digest));
        assert_eq!(stored.width, 64);
        assert_eq!(stored.height, 48);
        assert!(stored.size > 0);

        // 原图落在 <前2位>/<file_name>；缩略图此刻尚未生成（移出热路径）。
        let origin = store.origin_path(&stored.file_name);
        let thumb = store.thumbnail_path(&stored.file_name);
        assert!(origin.exists(), "origin should exist: {origin:?}");
        assert!(
            !thumb.exists(),
            "thumbnail should NOT exist before ensure_thumbnail: {thumb:?}"
        );
        assert_eq!(
            origin.parent().unwrap().file_name().unwrap().to_str(),
            Some(&stored.content_digest[..2])
        );
        // 原图字节与输入一致（未改动）。
        assert_eq!(std::fs::read(&origin).unwrap(), payload.bytes);
    }

    #[test]
    fn ensure_thumbnail_generates_then_caches() {
        let (_dir, store) = temp_store();
        let payload = ImagePayload {
            bytes: sample_png(64, 48),
            width: 64,
            height: 48,
            source_path: None,
        };
        let stored = store.store(&payload).unwrap();

        // 首次：从原图生成缩略图并返回其路径。
        let thumb = store.ensure_thumbnail(&stored.file_name).unwrap();
        assert!(thumb.exists(), "thumbnail should be generated: {thumb:?}");
        assert_eq!(thumb, store.thumbnail_path(&stored.file_name));
        let first_bytes = std::fs::read(&thumb).unwrap();
        assert!(!first_bytes.is_empty());

        // 再次：命中缓存，路径一致、内容不变（幂等，不重复编码）。
        let thumb2 = store.ensure_thumbnail(&stored.file_name).unwrap();
        assert_eq!(thumb, thumb2);
        assert_eq!(std::fs::read(&thumb2).unwrap(), first_bytes);
    }

    #[test]
    fn ensure_thumbnail_errors_when_origin_missing() {
        let (_dir, store) = temp_store();
        // 原图从未落盘：ensure_thumbnail 读不到原图，报错而非 panic。
        let result = store.ensure_thumbnail("0000000000000000.png");
        assert!(result.is_err());
    }

    #[test]
    fn store_is_idempotent_for_same_bytes() {
        let (_dir, store) = temp_store();
        let payload = ImagePayload {
            bytes: sample_png(32, 32),
            width: 32,
            height: 32,
            source_path: None,
        };

        let a = store.store(&payload).unwrap();
        let b = store.store(&payload).unwrap();
        // 同字节 → 同文件名 / 同 digest，幂等。
        assert_eq!(a.file_name, b.file_name);
        assert_eq!(a.content_digest, b.content_digest);
    }

    #[test]
    fn remove_deletes_origin_and_thumbnail_idempotently() {
        let (_dir, store) = temp_store();
        let payload = ImagePayload {
            bytes: sample_png(40, 30),
            width: 40,
            height: 30,
            source_path: None,
        };
        let stored = store.store(&payload).unwrap();
        store.ensure_thumbnail(&stored.file_name).unwrap();

        let origin = store.origin_path(&stored.file_name);
        let thumb = store.thumbnail_path(&stored.file_name);
        assert!(origin.exists() && thumb.exists());

        store.remove(&stored.file_name).unwrap();
        assert!(!origin.exists(), "origin should be removed");
        assert!(!thumb.exists(), "thumbnail should be removed");
        // 分片目录已空 → 一并清理。
        assert!(
            !origin.parent().unwrap().exists(),
            "empty origin shard dir should be removed"
        );
        assert!(
            !thumb.parent().unwrap().exists(),
            "empty thumbnail shard dir should be removed"
        );

        // 再次删除：文件已不存在，仍成功（幂等）。
        store.remove(&stored.file_name).unwrap();
    }

    #[test]
    fn remove_keeps_shard_dir_when_other_image_shares_prefix() {
        let (_dir, store) = temp_store();
        let payload = ImagePayload {
            bytes: sample_png(40, 30),
            width: 40,
            height: 30,
            source_path: None,
        };
        let stored = store.store(&payload).unwrap();
        let shard = store
            .origin_path(&stored.file_name)
            .parent()
            .unwrap()
            .to_path_buf();

        // 模拟同前缀的另一张图占用同一分片目录。
        let sibling = shard.join("sibling.png");
        std::fs::write(&sibling, b"x").unwrap();

        store.remove(&stored.file_name).unwrap();
        // 目标图已删，但分片目录非空 → 必须保留，sibling 不受影响。
        assert!(!store.origin_path(&stored.file_name).exists());
        assert!(shard.exists(), "non-empty shard dir must be kept");
        assert!(sibling.exists(), "sibling image must survive");
    }

    #[test]
    fn remove_succeeds_when_thumbnail_never_generated() {
        let (_dir, store) = temp_store();
        let payload = ImagePayload {
            bytes: sample_png(16, 16),
            width: 16,
            height: 16,
            source_path: None,
        };
        let stored = store.store(&payload).unwrap();
        // 只落了原图，缩略图从未生成；remove 不应因缩略图缺失而失败。
        assert!(!store.thumbnail_path(&stored.file_name).exists());
        store.remove(&stored.file_name).unwrap();
        assert!(!store.origin_path(&stored.file_name).exists());
    }

    #[test]
    fn path_resolution_matches_store_layout() {
        let (_dir, store) = temp_store();
        let file_name = "abcdef0123456789.png";
        assert_eq!(
            store.origin_path(file_name),
            store
                .images_root()
                .join("origin")
                .join("ab")
                .join(file_name)
        );
        assert_eq!(
            store.thumbnail_path(file_name),
            store
                .images_root()
                .join("thumbnails")
                .join("ab")
                .join(file_name)
        );
    }

    #[test]
    fn image_ref_parses_managed_and_external_forms() {
        assert_eq!(
            ImageRef::parse("abcdef0123.png"),
            ImageRef::Managed("abcdef0123.png".to_owned())
        );

        let path = std::env::temp_dir().join("ecopaste-ref.png");
        assert_eq!(ImageRef::parse(path.to_str().unwrap()), {
            ImageRef::External(path)
        });
    }

    #[test]
    fn referenceable_extensions_cover_png_and_jpeg_only() {
        for ok in ["a.png", "a.PNG", "a.jpg", "a.JPEG"] {
            assert!(
                is_referenceable_image_path(ok),
                "{ok} should be referenceable"
            );
        }
        for bad in ["a.gif", "a.webp", "a.svg", "a.heic", "a.png.exe", "png"] {
            assert!(
                !is_referenceable_image_path(bad),
                "{bad} should not be referenceable"
            );
        }
    }

    #[test]
    fn external_thumbnail_caches_and_keeps_source_untouched() {
        let (dir, store) = temp_store();
        let source = dir.path().join("photo.png");
        std::fs::write(&source, sample_png(64, 48)).unwrap();

        let image = ImageRef::External(source.clone());
        let thumb = store.ensure_thumbnail_for(&image).unwrap();
        assert_ne!(thumb, source);
        assert!(thumb.exists());
        assert!(thumb.starts_with(store.images_root().join("thumbnails")));

        // 删除记录只清缓存，绝不删用户文件。
        store.remove_ref(&image).unwrap();
        assert!(source.exists());
        assert!(!thumb.exists());
    }

    /// 极简自清理临时目录（避免引第三方 tempfile 依赖）。
    mod tempdir_guard {
        use std::path::{Path, PathBuf};

        pub struct TempDir(PathBuf);

        impl TempDir {
            pub fn new() -> Self {
                let path = std::env::temp_dir()
                    .join(format!("ecopaste-imgstore-{}", uuid::Uuid::new_v4()));
                std::fs::create_dir_all(&path).unwrap();
                Self(path)
            }
            pub fn path(&self) -> &Path {
                &self.0
            }
        }

        impl Drop for TempDir {
            fn drop(&mut self) {
                std::fs::remove_dir_all(&self.0).ok();
            }
        }
    }
}
