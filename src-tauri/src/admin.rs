//! Windows administrator launch support.
//!
//! The persistent setting records intent. The current process token remains the
//! source of truth for whether the app is actually elevated.

#[cfg(target_os = "windows")]
use std::path::{Path, PathBuf};

#[cfg(target_os = "windows")]
use anyhow::Context;
#[cfg(target_os = "windows")]
use serde::Deserialize;

#[cfg(target_os = "windows")]
use crate::core::windows_args;
use crate::core::{AppError, Result};

/// 提权重启标记：UAC 重启和计划任务动作都会写入，用于阻止未提权实例再次抬权。
/// 它本身不代表“启动来源”，用户主动提权重启也带它。
#[cfg(target_os = "windows")]
const ADMIN_RESTARTED_ARG: &str = "--ecopaste-admin-restarted";
/// 只由计划任务动作写入的静默标记：出现它才说明本次启动是登录时应用自己拉起的。
/// 用户主动提权重启只有 `ADMIN_RESTARTED_ARG`，不能据此吞掉用户的前景窗口请求。
#[cfg(target_os = "windows")]
const TASK_LAUNCH_ARG: &str = "--ecopaste-admin-task";
#[cfg(target_os = "windows")]
const TASK_NAME: &str = "EcoPasteAdmin";
#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;
#[cfg(target_os = "windows")]
const SETTINGS_FILENAME: &str = "settings.json";
#[cfg(target_os = "windows")]
const STORAGE_MANIFEST_FILENAME: &str = "storage.json";
#[cfg(target_os = "windows")]
const DEV_ENV_DIR: &str = "dev";
#[cfg(target_os = "windows")]
const PROD_ENV_DIR: &str = "prod";

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminLaunchStatus {
    pub configured: bool,
    pub running_as_admin: bool,
    pub task_ready: bool,
}

#[cfg(target_os = "windows")]
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct EarlySettings {
    general: EarlyGeneral,
}

#[cfg(target_os = "windows")]
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct EarlyGeneral {
    auto_start: bool,
    run_as_admin: bool,
}

#[cfg(target_os = "windows")]
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StorageManifest {
    data_dir: PathBuf,
    environment: String,
    version: u16,
}

pub fn status(configured: bool) -> AdminLaunchStatus {
    AdminLaunchStatus {
        configured,
        running_as_admin: is_running_as_admin(),
        task_ready: is_scheduled_task_ready(),
    }
}

#[cfg(target_os = "windows")]
pub fn is_running_as_admin() -> bool {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token_handle = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token_handle).is_err() {
            return false;
        }

        let mut elevation = TOKEN_ELEVATION::default();
        let mut return_length = 0_u32;
        let result = GetTokenInformation(
            token_handle,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut _),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut return_length,
        );

        let _ = CloseHandle(token_handle);

        result.is_ok() && elevation.TokenIsElevated != 0
    }
}

#[cfg(not(target_os = "windows"))]
pub fn is_running_as_admin() -> bool {
    false
}

pub fn is_scheduled_task_ready() -> bool {
    #[cfg(target_os = "windows")]
    {
        is_scheduled_task_exists() && is_scheduled_task_path_valid()
    }

    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

/// Keep the highest-privilege logon task aligned with both persisted intents.
/// The task is used as the Windows autostart entry only when administrator mode
/// and autostart are both enabled.
pub fn sync_scheduled_task(configured: bool, auto_start: bool) -> bool {
    #[cfg(target_os = "windows")]
    {
        if configured && auto_start {
            if !is_running_as_admin() {
                return is_scheduled_task_ready();
            }
            if is_scheduled_task_ready() {
                if let Err(err) = ensure_scheduled_task_runtime_policy() {
                    log::warn!("align administrator task power policy failed: {err}");
                }
                return true;
            }

            if let Err(err) = create_scheduled_task() {
                log::warn!("sync admin scheduled task failed: {err}");
                return false;
            }
            return is_scheduled_task_ready();
        }

        if is_scheduled_task_exists() {
            if let Err(err) = delete_scheduled_task() {
                log::warn!("delete admin scheduled task failed: {err}");
            }
        }
        false
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = configured;
        let _ = auto_start;
        false
    }
}

pub fn launch_elevated_current_process() -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        if try_launch_elevated_current_process() {
            return Ok(());
        }

        Err(AppError::Other(anyhow::anyhow!(
            "administrator permission request was cancelled or failed"
        )))
    }

    #[cfg(not(target_os = "windows"))]
    {
        Err(AppError::Other(anyhow::anyhow!(
            "administrator launch is only available on Windows"
        )))
    }
}

/// 启动时的自动提权判定。`instance_id` 是应用的 bundle identifier，用来探测
/// `single_instance` 插件是否已经注册了主实例。
pub fn handle_startup_auto_elevation(instance_id: &str) {
    #[cfg(target_os = "windows")]
    {
        if cfg!(debug_assertions) {
            return;
        }

        let Ok(early) = early_admin_settings() else {
            return;
        };
        if !early.general.run_as_admin {
            return;
        }

        if is_running_as_admin() {
            if early.general.auto_start {
                sync_scheduled_task(true, true);
            }
            return;
        }

        if has_admin_restart_marker() {
            return;
        }

        // 已有主实例时，本进程只是把 argv 转发过去的第二实例。此时再提权一次既没有
        // 意义，还会因为固定任务动作丢掉原始参数、把“用户主动重复打开”变成任务静默
        // 启动，导致 single_instance 回调吞掉偏好窗口。提权只属于第一个实例。
        if is_primary_instance_registered(instance_id) {
            return;
        }

        if try_launch_elevated_current_process() {
            std::process::exit(0);
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = instance_id;
    }
}

/// `single_instance` 插件在 setup 阶段创建隐藏窗口 `<id>-sic/<id>-siw`，第二实例
/// 只有找到这个窗口才会把 argv 转发给主实例。这里只做只读查询：不创建互斥量或
/// 窗口，避免与插件抢注册；窗口查询也不受 UIPI 限制，能跨完整性级别看到主实例。
#[cfg(target_os = "windows")]
fn is_primary_instance_registered(instance_id: &str) -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;

    let class_name = wide_null(&format!("{instance_id}-sic"));
    let window_name = wide_null(&format!("{instance_id}-siw"));

    let hwnd = unsafe { FindWindowW(PCWSTR(class_name.as_ptr()), PCWSTR(window_name.as_ptr())) };

    // `windows` 0.52 的 HWND 没有 `is_invalid()`，空句柄就是 0。
    hwnd.0 != 0
}

#[cfg(target_os = "windows")]
fn is_scheduled_task_exists() -> bool {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    let output = Command::new("schtasks")
        .args(["/Query", "/TN", TASK_NAME])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    matches!(output, Ok(output) if output.status.success())
}

#[cfg(target_os = "windows")]
fn query_scheduled_task_xml() -> Option<String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    let output = Command::new("schtasks")
        .args(["/Query", "/TN", TASK_NAME, "/XML", "ONE"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }

    Some(decode_command_output(&output.stdout))
}

#[cfg(target_os = "windows")]
fn is_scheduled_task_path_valid() -> bool {
    let current_exe = match std::env::current_exe() {
        Ok(path) => path.to_string_lossy().to_lowercase(),
        Err(_) => return false,
    };
    let Some(task_xml) = query_scheduled_task_xml() else {
        return false;
    };

    scheduled_task_xml_is_valid(&task_xml, &current_exe)
}

#[cfg(target_os = "windows")]
fn scheduled_task_xml_is_valid(task_xml: &str, current_exe: &str) -> bool {
    let task_xml = task_xml.to_lowercase();
    // 任务计划程序允许把条目保留为禁用状态：只比对存在性与路径会把“已禁用”误判为
    // 可用，表现为设置页显示开机启动已开启、登录时却什么都不发生。禁用位可能落在
    // 任务 <Settings> 或 <LogonTrigger> 上，前者用剔除空白后的文本检测。
    // 动作必须带静默标记：升级前创建的任务只有提权重启标记，判为不可用才能让提权
    // 启动按新动作重建，否则登录时仍会按“用户重复打开”处理而弹出偏好窗口。
    let dense = task_xml
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .collect::<String>();

    task_xml.contains(&current_exe.to_lowercase())
        && task_xml.contains("<logontrigger")
        && task_xml.contains(TASK_LAUNCH_ARG)
        && !dense.contains("<enabled>false</enabled>")
}

/// `schtasks /Create` 沿用任务计划程序默认的电源策略：只在交流电下启动、切换电池即停止，
/// 并把运行时长限制在 72 小时。对常驻的剪贴板工具意味着笔记本用电池登录时完全不启动
/// （而此时注册表启动项已被关闭，等于自启动静默失效），以及在连续运行 72 小时后被杀掉。
/// 这里不改手写 XML 的创建方式，而是把系统导出的 XML 改三处值后回灌，避免 schema 风险。
///
/// 任务计划程序导出时会省略等于默认值的条目：`DisallowStartIfOnBatteries` /
/// `StopIfGoingOnBatteries` 默认 `true`，新建任务的导出一律没有 `<ExecutionTimeLimit>`
/// （默认 `PT72H`，可由 `Get-ScheduledTask` 证实）。所以三处值可能只存在一部分，
/// 缺失的必须补进 `<Settings>`，只改写已有条目会让新建任务永远保留默认限制。
#[cfg(target_os = "windows")]
fn relaxed_task_runtime_policy_xml(task_xml: &str) -> Option<String> {
    let mut xml = task_xml.to_owned();
    let mut patched = 0;

    for (element, value) in [
        ("DisallowStartIfOnBatteries", "false"),
        ("StopIfGoingOnBatteries", "false"),
        ("ExecutionTimeLimit", "PT0S"),
    ] {
        if let Some(next) = set_or_insert_task_xml_element(&xml, element, value) {
            if next != xml {
                patched += 1;
            }
            xml = next;
        }
    }

    (patched > 0).then_some(xml)
}

#[cfg(target_os = "windows")]
fn task_runtime_policy_is_relaxed(task_xml: &str) -> bool {
    let task_xml = task_xml.to_lowercase();

    task_xml.contains("<disallowstartifonbatteries>false</disallowstartifonbatteries>")
        && task_xml.contains("<stopifgoingonbatteries>false</stopifgoingonbatteries>")
        && task_xml.contains("<executiontimelimit>pt0s</executiontimelimit>")
}

/// 把任务 XML 中某个元素的首个文本值替换掉；元素不存在时返回 None 交给调用方决定。
#[cfg(target_os = "windows")]
fn set_task_xml_element_text(xml: &str, element: &str, value: &str) -> Option<String> {
    let open = format!("<{element}>");
    let close = format!("</{element}>");

    let open_at = find_ascii_case_insensitive(xml, &open, 0)?;
    let text_start = open_at + open.len();
    let close_rel = find_ascii_case_insensitive(&xml[text_start..], &close, 0)?;
    let text_end = text_start + close_rel;

    let mut patched = String::with_capacity(xml.len() + value.len());
    patched.push_str(&xml[..text_start]);
    patched.push_str(value);
    patched.push_str(&xml[text_end..]);
    Some(patched)
}

/// 元素已存在就改写文本，缺失就补进 `<Settings>`，保证回灌后的任务一定带上目标值。
#[cfg(target_os = "windows")]
fn set_or_insert_task_xml_element(xml: &str, element: &str, value: &str) -> Option<String> {
    if let Some(patched) = set_task_xml_element_text(xml, element, value) {
        return Some(patched);
    }

    insert_task_xml_settings_element(xml, element, value)
}

/// 在 `<Settings>` 闭合标签前插入一个条目；`<Settings>` 本身不存在时返回 None。
/// 任务计划程序对 `<Settings>` 子元素顺序不敏感（系统里既有任务的实际顺序并不一致）。
#[cfg(target_os = "windows")]
fn insert_task_xml_settings_element(xml: &str, element: &str, value: &str) -> Option<String> {
    let settings_open = find_ascii_case_insensitive(xml, "<Settings", 0)?;
    let open_tag_end = settings_open + xml[settings_open..].find('>')? + 1;
    let open_tag = &xml[settings_open..open_tag_end];
    let entry = format!("<{element}>{value}</{element}>");

    // 所有条目都等于默认值时，任务计划程序可能把整个 `<Settings>` 导成自闭合标签。
    // 这时没有 `</Settings>` 可以插入，必须先把开标签展开，否则三个值一个都写不进去。
    if let Some(head) = open_tag.trim_end().strip_suffix("/>") {
        let mut patched = String::with_capacity(xml.len() + entry.len() + 16);
        patched.push_str(&xml[..settings_open]);
        patched.push_str(head.trim_end());
        patched.push('>');
        patched.push_str(&entry);
        patched.push_str("</Settings>");
        patched.push_str(&xml[open_tag_end..]);
        return Some(patched);
    }

    let close_rel = find_ascii_case_insensitive(&xml[open_tag_end..], "</Settings>", 0)?;
    let close_at = open_tag_end + close_rel;

    let mut patched = String::with_capacity(xml.len() + entry.len() + 4);
    patched.push_str(&xml[..close_at]);
    patched.push_str(&entry);
    patched.push_str("\n  ");
    patched.push_str(&xml[close_at..]);
    Some(patched)
}

/// 只在 ASCII 上做不区分大小写匹配；任务 XML 里可能出现中文安装路径，不能用整体
/// 小写后的字节偏移去切片。
#[cfg(target_os = "windows")]
fn find_ascii_case_insensitive(haystack: &str, needle: &str, from: usize) -> Option<usize> {
    if needle.is_empty() {
        return None;
    }

    let mut start = from;
    while start + needle.len() <= haystack.len() {
        if haystack.is_char_boundary(start)
            && haystack.is_char_boundary(start + needle.len())
            && haystack[start..start + needle.len()].eq_ignore_ascii_case(needle)
        {
            return Some(start);
        }
        start += 1;
    }

    None
}

#[cfg(target_os = "windows")]
fn apply_scheduled_task_runtime_policy(task_xml: &str) -> Result<()> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    if task_runtime_policy_is_relaxed(task_xml) {
        return Ok(());
    }

    // 只有连 `<Settings>` 都找不到时才会拿不到补丁。这种情况必须报错：静默返回
    // 成功会让任务一直保留默认电源策略，笔记本用电池登录时自启动会失效。
    let Some(patched) = relaxed_task_runtime_policy_xml(task_xml) else {
        return Err(AppError::Other(anyhow::anyhow!(
            "task XML has no <Settings> block to rewrite"
        )));
    };
    if !task_runtime_policy_is_relaxed(&patched) {
        return Err(AppError::Other(anyhow::anyhow!(
            "task XML power policy was not fully rewritten"
        )));
    }

    let path = std::env::temp_dir().join(format!(
        "ecopaste-admin-task-{}-{:016x}.xml",
        std::process::id(),
        rand::random::<u64>()
    ));
    if let Err(err) = write_utf16_task_xml(&path, &patched) {
        return Err(AppError::Other(anyhow::anyhow!(
            "write patched task XML failed: {err}"
        )));
    }

    let output = Command::new("schtasks")
        .args([
            "/Create",
            "/TN",
            TASK_NAME,
            "/XML",
            &path.to_string_lossy(),
            "/F",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    let _ = std::fs::remove_file(&path);

    let Ok(output) = output else {
        return Err(AppError::Other(anyhow::anyhow!(
            "register patched task XML failed"
        )));
    };
    if !output.status.success() {
        let stderr = decode_command_output(&output.stderr);
        return Err(AppError::Other(anyhow::anyhow!(
            "register patched task XML failed: {stderr}"
        )));
    }

    Ok(())
}

/// 任务计划程序要求 `/Create /XML` 的输入是 UTF-16；导出的 XML 声明同样写着 UTF-16。
#[cfg(target_os = "windows")]
fn write_utf16_task_xml(path: &std::path::Path, task_xml: &str) -> std::io::Result<()> {
    use std::io::Write;

    let mut bytes = Vec::with_capacity(task_xml.len() * 2 + 2);
    bytes.extend_from_slice(&[0xff, 0xfe]);
    for unit in task_xml.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }

    // `create_new` 拒绝已存在的路径：同用户的其它进程既不能预先占位，也不能用
    // 符号链接把提权实例写出的 XML 重定向到别处。
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(&bytes)
}

/// 已有任务（升级前创建）也会带着默认电源策略，需要在提权启动时补齐一次。
#[cfg(target_os = "windows")]
fn ensure_scheduled_task_runtime_policy() -> Result<()> {
    let Some(task_xml) = query_scheduled_task_xml() else {
        return Err(AppError::Other(anyhow::anyhow!(
            "administrator launch task is not readable"
        )));
    };
    if task_runtime_policy_is_relaxed(&task_xml) {
        return Ok(());
    }

    apply_scheduled_task_runtime_policy(&task_xml)
}

#[cfg(target_os = "windows")]
fn create_scheduled_task() -> Result<()> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    let exe = std::env::current_exe().context("failed to resolve current executable")?;
    let action = scheduled_task_action(&exe);

    let _ = Command::new("schtasks")
        .args(["/Delete", "/TN", TASK_NAME, "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    let output = Command::new("schtasks")
        .args([
            "/Create", "/TN", TASK_NAME, "/TR", &action, "/SC", "ONLOGON", "/RL", "HIGHEST", "/F",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .context("failed to create administrator launch task")?;

    if !output.status.success() {
        let stderr = decode_command_output(&output.stderr);
        return Err(AppError::Other(anyhow::anyhow!(
            "failed to create administrator launch task: {stderr}"
        )));
    }

    match query_scheduled_task_xml() {
        Some(task_xml) => {
            if let Err(err) = apply_scheduled_task_runtime_policy(&task_xml) {
                log::warn!("relax administrator task power policy failed: {err}");
            }
        }
        None => log::warn!(
            "administrator launch task XML is unreadable; power policy keeps Task Scheduler defaults"
        ),
    }

    Ok(())
}

#[cfg(target_os = "windows")]
fn delete_scheduled_task() -> Result<()> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    let output = Command::new("schtasks")
        .args(["/Delete", "/TN", TASK_NAME, "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .context("failed to delete administrator launch task")?;

    if output.status.success() {
        return Ok(());
    }

    let stderr = decode_command_output(&output.stderr);
    Err(AppError::Other(anyhow::anyhow!(
        "failed to delete administrator launch task: {stderr}"
    )))
}

#[cfg(target_os = "windows")]
fn decode_command_output(bytes: &[u8]) -> String {
    let utf16 = bytes.len() >= 2
        && bytes.len().is_multiple_of(2)
        && (bytes.starts_with(&[0xff, 0xfe])
            || bytes
                .chunks_exact(2)
                .take(64)
                .filter(|chunk| chunk[1] == 0)
                .count()
                > 16);

    if !utf16 {
        return String::from_utf8_lossy(bytes).into_owned();
    }

    let bytes = bytes.strip_prefix(&[0xff, 0xfe]).unwrap_or(bytes);
    let units = bytes
        .chunks_exact(2)
        .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
        .collect::<Vec<_>>();

    String::from_utf16_lossy(&units)
}

#[cfg(target_os = "windows")]
fn run_via_scheduled_task() -> bool {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    let output = Command::new("schtasks")
        .args(["/Run", "/TN", TASK_NAME])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    matches!(output, Ok(output) if output.status.success())
}

#[cfg(target_os = "windows")]
fn try_launch_elevated_current_process() -> bool {
    if can_use_scheduled_task_for_current_args()
        && is_scheduled_task_exists()
        && is_scheduled_task_path_valid()
        && run_via_scheduled_task()
    {
        return true;
    }

    try_launch_with_uac()
}

#[cfg(target_os = "windows")]
fn try_launch_with_uac() -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let params = restart_args()
        .into_iter()
        .map(|arg| windows_args::quote_arg(&arg))
        .collect::<Vec<_>>()
        .join(" ");

    let operation = wide_null("runas");
    let file: Vec<u16> = exe
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let params = wide_null(&params);

    unsafe {
        let result = ShellExecuteW(
            None,
            PCWSTR(operation.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR(params.as_ptr()),
            PCWSTR(std::ptr::null()),
            SW_SHOWNORMAL,
        );

        result.0 as usize > 32
    }
}

#[cfg(target_os = "windows")]
fn early_admin_settings() -> Result<EarlySettings> {
    let Some(base) = std::env::var_os("LOCALAPPDATA") else {
        return Ok(EarlySettings::default());
    };

    let bootstrap = PathBuf::from(base)
        .join("com.ayangweb.eco-paste")
        .join(env_dir());
    let data_dir = early_data_dir(&bootstrap)?;
    let settings_path = data_dir.join("config").join(SETTINGS_FILENAME);
    if !settings_path.exists() {
        return Ok(EarlySettings::default());
    }

    let content = std::fs::read_to_string(&settings_path)
        .with_context(|| format!("failed to read early settings at {settings_path:?}"))?;
    let settings: EarlySettings =
        serde_json::from_str(&content).context("failed to parse early settings")?;

    Ok(settings)
}

#[cfg(target_os = "windows")]
fn early_data_dir(bootstrap: &Path) -> Result<PathBuf> {
    let default = bootstrap.to_path_buf();
    let manifest_path = bootstrap.join(STORAGE_MANIFEST_FILENAME);
    if !manifest_path.exists() {
        return Ok(default);
    }

    let content = std::fs::read_to_string(&manifest_path)
        .with_context(|| format!("failed to read storage manifest at {manifest_path:?}"))?;
    let manifest: StorageManifest =
        serde_json::from_str(&content).context("failed to parse storage manifest")?;
    if manifest.version != 1 || manifest.environment != env_dir() || !manifest.data_dir.exists() {
        return Ok(default);
    }

    Ok(manifest.data_dir)
}

#[cfg(target_os = "windows")]
fn scheduled_task_action(exe: &Path) -> String {
    format!(
        "{} {} {}",
        windows_args::quote_arg(exe.to_string_lossy()),
        windows_args::quote_arg(ADMIN_RESTARTED_ARG),
        windows_args::quote_arg(TASK_LAUNCH_ARG)
    )
}

#[cfg(target_os = "windows")]
fn can_use_scheduled_task_for_current_args() -> bool {
    scheduled_task_supports_args(&std::env::args().skip(1).collect::<Vec<_>>())
}

/// 固定任务的动作只能携带内部标记，无法保留文件关联路径等外部参数，因此这类
/// 启动仍走 UAC，保证参数原样传给提权实例。
///
/// `--auto-launch` 允许通过任务提权：否则一旦任务缺失或被重建，注册表启动项
/// 会在每次登录回退到 UAC 弹窗，也就是本任务要修的问题。代价是提权实例拿不到
/// 该参数，而它唯一用途是第二实例的“不弹窗”判定（见 `lib.rs`），且该判定已按
/// 内部标记一并放宽；任务动作自带 `TASK_LAUNCH_ARG`，所以静默判定不受影响。
#[cfg(target_os = "windows")]
fn scheduled_task_supports_args(args: &[String]) -> bool {
    args.iter().all(|arg| {
        arg == ADMIN_RESTARTED_ARG
            || arg == TASK_LAUNCH_ARG
            || arg == crate::autostart::AUTO_LAUNCH_ARG
    })
}

#[cfg(target_os = "windows")]
fn has_admin_restart_marker() -> bool {
    std::env::args().any(|arg| arg == ADMIN_RESTARTED_ARG)
}

/// 判断某个实例是否由计划任务在登录时静默拉起（包括被 `schtasks /Run` 再拉起的
/// 第二实例）。只有任务动作自带的静默标记才算数：用户主动提权重启同样带
/// `ADMIN_RESTARTED_ARG`，仍属于用户在重复打开应用，必须照常显示前景窗口。
/// 用户重复打开时本进程会在主实例已注册的情况下跳过提权（见
/// `handle_startup_auto_elevation`），因此这条判定不会吞掉用户的前景窗口请求。
pub fn is_task_launch(args: &[String]) -> bool {
    #[cfg(target_os = "windows")]
    {
        args.iter().any(|arg| arg == TASK_LAUNCH_ARG)
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = args;
        false
    }
}

#[cfg(target_os = "windows")]
fn restart_args() -> Vec<String> {
    let mut args = std::env::args()
        .skip(1)
        .filter(|arg| arg != ADMIN_RESTARTED_ARG)
        .collect::<Vec<_>>();
    args.push(ADMIN_RESTARTED_ARG.to_owned());
    args
}

#[cfg(target_os = "windows")]
fn env_dir() -> &'static str {
    if cfg!(dev) {
        DEV_ENV_DIR
    } else {
        PROD_ENV_DIR
    }
}

#[cfg(target_os = "windows")]
fn wide_null(value: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;

    std::ffi::OsStr::new(value)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::{
        decode_command_output, is_task_launch, relaxed_task_runtime_policy_xml,
        scheduled_task_supports_args, scheduled_task_xml_is_valid, task_runtime_policy_is_relaxed,
        ADMIN_RESTARTED_ARG, TASK_LAUNCH_ARG,
    };

    fn task_xml(exe: &str) -> String {
        format!(
            "<Task><Triggers><LogonTrigger><Enabled>true</Enabled></LogonTrigger></Triggers>\
             <Settings><Enabled>true</Enabled></Settings>\
             <Actions><Exec><Command>{exe}</Command>\
             <Arguments>{ADMIN_RESTARTED_ARG} {TASK_LAUNCH_ARG}</Arguments>\
             </Exec></Actions></Task>"
        )
    }

    #[test]
    fn admin_task_requires_logon_trigger_marker_and_current_executable() {
        let exe = r"c:\program files\ecopaste\ecopaste.exe";
        let valid = task_xml(exe);
        let one_time = valid.replace("<LogonTrigger", "<TimeTrigger");
        // 升级前的任务动作只有提权重启标记，缺少静默标记时必须判为不可用。
        let legacy_action = valid.replace(&format!(" {TASK_LAUNCH_ARG}"), "");
        let no_marker = valid.replace(TASK_LAUNCH_ARG, "");

        assert!(scheduled_task_xml_is_valid(&valid, exe));
        assert!(!scheduled_task_xml_is_valid(&one_time, exe));
        assert!(!scheduled_task_xml_is_valid(&legacy_action, exe));
        assert!(!scheduled_task_xml_is_valid(&no_marker, exe));
        assert!(!scheduled_task_xml_is_valid(
            &valid,
            r"c:\other\ecopaste.exe"
        ));
    }

    #[test]
    fn disabled_task_or_trigger_is_not_treated_as_ready() {
        let exe = r"c:\program files\ecopaste\ecopaste.exe";
        let valid = task_xml(exe);
        let disabled_task = valid.replace(
            "<Settings><Enabled>true</Enabled></Settings>",
            "<Settings><Enabled>false</Enabled></Settings>",
        );
        let disabled_trigger = valid.replace(
            "<LogonTrigger><Enabled>true</Enabled>",
            "<LogonTrigger><Enabled>false</Enabled>",
        );
        let spaced_disabled = valid.replace(
            "<Settings><Enabled>true</Enabled></Settings>",
            "<Settings><Enabled> false </Enabled></Settings>",
        );

        assert!(scheduled_task_xml_is_valid(&valid, exe));
        assert!(!scheduled_task_xml_is_valid(&disabled_task, exe));
        assert!(!scheduled_task_xml_is_valid(&disabled_trigger, exe));
        assert!(!scheduled_task_xml_is_valid(&spaced_disabled, exe));
    }

    #[test]
    fn task_routing_accepts_autostart_but_rejects_external_paths() {
        let marker = ADMIN_RESTARTED_ARG.to_owned();
        let task = TASK_LAUNCH_ARG.to_owned();
        let auto = crate::autostart::AUTO_LAUNCH_ARG.to_owned();
        let backup = r"C:\Backups\history.ecopastebak".to_owned();

        let cases: Vec<(Vec<String>, bool)> = vec![
            (vec![], true),
            (vec![marker.clone()], true),
            (vec![task.clone()], true),
            (vec![auto.clone()], true),
            (vec![marker.clone(), auto.clone()], true),
            (vec![task.clone(), marker.clone(), auto.clone()], true),
            (vec![auto.clone(), task.clone(), marker.clone()], true),
            (vec![backup.clone()], false),
            (vec![auto.clone(), backup.clone()], false),
            (vec![marker.clone(), backup.clone()], false),
            (vec![task.clone(), backup], false),
            (vec!["--unknown".to_owned()], false),
            (vec![auto, task, marker, "--unknown".to_owned()], false),
        ];

        for (args, expected) in cases {
            assert_eq!(scheduled_task_supports_args(&args), expected, "{args:?}");
        }
    }

    #[test]
    fn silent_task_launch_is_distinguished_from_user_relaunch() {
        let marker = ADMIN_RESTARTED_ARG.to_owned();
        let task = TASK_LAUNCH_ARG.to_owned();

        // 用户主动提权重启只带提权重启标记：仍要照常显示前景窗口。
        assert!(!is_task_launch(&[]));
        assert!(!is_task_launch(std::slice::from_ref(&marker)));
        assert!(!is_task_launch(&[
            marker.clone(),
            crate::autostart::AUTO_LAUNCH_ARG.to_owned()
        ]));
        // 只有计划任务动作自带的静默标记才表示登录时由应用自己拉起。
        assert!(is_task_launch(std::slice::from_ref(&task)));
        assert!(is_task_launch(&[marker, task]));
    }

    /// 本机真实导出的任务 XML（`schtasks /Query /XML ONE`，原样）。任务计划程序会省略
    /// 等于默认值的条目，所以 `<Settings>` 里既没有 `<ExecutionTimeLimit>`（默认 `PT72H`），
    /// 也没有 `<Enabled>` 等默认条目——这正是只看已有条目会漏改的地方。动作是升级前的
    /// 形状（只有提权重启标记），只用于电源策略改写与身份保留的断言。
    const EXPORTED_TASK_XML: &str = r#"<?xml version="1.0" encoding="UTF-16"?>

<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">

  <RegistrationInfo>
    <Author>HEIPA\heipa</Author>
    <URI>\EcoPasteAdmin</URI>
  </RegistrationInfo>

  <Principals>
    <Principal id="Author">
      <UserId>S-1-5-21-266699817-3878149135-3508810660-1001</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>

  <Settings>
    <DisallowStartIfOnBatteries>true</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>true</StopIfGoingOnBatteries>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <IdleSettings>
      <Duration>PT10M</Duration>
      <WaitTimeout>PT1H</WaitTimeout>
      <StopOnIdleEnd>true</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
  </Settings>

  <Triggers>
    <LogonTrigger>
      <StartBoundary>2026-11-20T03:38:00</StartBoundary>
    </LogonTrigger>
  </Triggers>

  <Actions Context="Author">
    <Exec>
      <Command>"C:\Program Files\EcoPaste\EcoPaste.exe"</Command>
      <Arguments>--ecopaste-admin-restarted</Arguments>
    </Exec>
  </Actions>
</Task>"#;

    #[test]
    fn exported_task_power_policy_is_relaxed_without_touching_identity() {
        let exe = r"c:\program files\ecopaste\ecopaste.exe";

        assert!(!task_runtime_policy_is_relaxed(EXPORTED_TASK_XML));
        let relaxed = relaxed_task_runtime_policy_xml(EXPORTED_TASK_XML).expect("patch expected");

        assert!(task_runtime_policy_is_relaxed(&relaxed));
        assert!(relaxed.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
        assert!(relaxed.contains("<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>"));
        // 真实导出缺少 `<ExecutionTimeLimit>`，必须补进去，否则任务仍被 72 小时限制。
        assert!(relaxed.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        // 身份、触发器与动作都必须原样保留，否则回灌会换掉启动来源。
        assert!(relaxed.contains(r#"<Command>"C:\Program Files\EcoPaste\EcoPaste.exe"</Command>"#));
        assert!(relaxed.contains(&format!("<Arguments>{ADMIN_RESTARTED_ARG}</Arguments>")));
        assert!(relaxed.contains("<LogonTrigger>"));
        assert!(relaxed.contains("<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>"));
        assert_eq!(relaxed.matches("<Task version").count(), 1);
        assert_eq!(relaxed.matches("</Task>").count(), 1);

        // 真实导出的是升级前的动作（只有提权重启标记），本身已不再算就绪；
        // 换成新动作后再改电源策略，必须仍然通过就绪校验。
        let upgraded = EXPORTED_TASK_XML.replace(
            &format!("<Arguments>{ADMIN_RESTARTED_ARG}</Arguments>"),
            &format!("<Arguments>{ADMIN_RESTARTED_ARG} {TASK_LAUNCH_ARG}</Arguments>"),
        );
        let relaxed_upgraded = relaxed_task_runtime_policy_xml(&upgraded).expect("patch expected");

        assert!(scheduled_task_xml_is_valid(&relaxed_upgraded, exe));
    }

    #[test]
    fn non_ascii_install_paths_survive_policy_rewrite() {
        let task_xml = EXPORTED_TASK_XML.replace(
            r"C:\Program Files\EcoPaste\EcoPaste.exe",
            r"C:\办公软件\EcoPaste\EcoPaste.exe",
        );

        let relaxed = relaxed_task_runtime_policy_xml(&task_xml).expect("patch expected");

        assert!(relaxed.contains(r#"<Command>"C:\办公软件\EcoPaste\EcoPaste.exe"</Command>"#));
        assert!(task_runtime_policy_is_relaxed(&relaxed));
    }

    #[test]
    fn settings_without_power_policy_gets_all_three_values_inserted() {
        let relaxed = relaxed_task_runtime_policy_xml("<Task><Settings></Settings></Task>")
            .expect("patch expected");

        assert!(relaxed.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
        assert!(relaxed.contains("<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>"));
        assert!(relaxed.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        assert!(task_runtime_policy_is_relaxed(&relaxed));
    }

    #[test]
    fn self_closing_settings_block_is_expanded_before_inserting() {
        // 全部条目都是默认值时，任务计划程序可能把 `<Settings>` 导成自闭合标签，
        // 这时没有 `</Settings>` 可插入，必须先展开再补三个值。
        let relaxed =
            relaxed_task_runtime_policy_xml("<Task><Settings /></Task>").expect("patch expected");

        assert!(relaxed.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
        assert!(relaxed.contains("<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>"));
        assert!(relaxed.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        assert!(relaxed.contains("<Settings>"));
        assert!(!relaxed.contains("<Settings />"));
        assert!(task_runtime_policy_is_relaxed(&relaxed));
    }

    #[test]
    fn already_relaxed_task_is_not_rewritten() {
        let relaxed_xml = "<Task><Settings>\
             <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\
             <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\
             <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>\
             </Settings></Task>";

        assert!(task_runtime_policy_is_relaxed(relaxed_xml));
        assert!(relaxed_task_runtime_policy_xml(relaxed_xml).is_none());
    }

    #[test]
    fn decodes_utf16_schtasks_output() {
        let text = "<Task><LogonTrigger/></Task>";
        let mut bytes = vec![0xff, 0xfe];
        for unit in text.encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }

        assert_eq!(decode_command_output(&bytes), text);
    }
}
