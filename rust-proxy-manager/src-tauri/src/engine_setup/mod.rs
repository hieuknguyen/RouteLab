//! Official online bootstrapper, pinned to a reviewed release. Never runs a
//! package before its exact length and SHA-256 have been verified.
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::io::AsyncWriteExt;

#[cfg(feature = "desktop")]
mod desktop;
#[cfg(windows)]
mod windows;
#[cfg(feature = "desktop")]
pub use desktop::*;

pub const ENGINE_VERSION: &str = "2.10.0";
pub const INSTALLER_NAME: &str = "ProxiFyre-2.10.0-win-x64-setup.exe";
pub const INSTALLER_URL: &str = "https://github.com/wiresock/proxifyre/releases/download/v2.10.0/ProxiFyre-2.10.0-win-x64-setup.exe";
pub const INSTALLER_SHA256: &str =
    "b8e2dcbb63845fe951e20849d649fba51b3c9b049b02f49d844a902975cd09e7";
pub const INSTALLER_BYTES: u64 = 3_023_638;
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[derive(Clone, Default, Serialize)]
pub struct Environment {
    pub supported: bool,
    pub framework_ready: bool,
    pub driver_installed: bool,
    pub installed_path: Option<String>,
    pub external_engine_running: bool,
    pub config_exists: bool,
    pub service_conflict: bool,
    #[serde(skip_serializing)]
    pub boot_time_ms: u64,
}
impl Environment {
    pub fn validate(&self) -> Result<(), String> {
        if !self.supported {
            return Err("Cài tự động hiện hỗ trợ Windows x64 trên CPU Intel/AMD; không cài driver x64 trên Windows ARM64".into());
        }
        if !self.framework_ready {
            return Err("Cần .NET Framework 4.7.2 trở lên. Cài thành phần này qua Windows Update rồi thử lại".into());
        }
        // Existing configs/services are adopted automatically. ConfigLease and
        // EngineHandover preserve and restore them around RouteLab routing.
        Ok(())
    }
    pub fn ready(&self) -> bool {
        self.driver_installed && self.installed_path.is_some()
    }
}
pub fn inspect() -> Result<Environment, String> {
    #[cfg(windows)]
    {
        windows::inspect()
    }
    #[cfg(not(windows))]
    {
        Ok(Environment::default())
    }
}

pub fn installer_result(code: u32) -> Result<bool, String> {
    match code {
        0 => Ok(false),
        3010 | 1641 => Ok(true),
        1602 | 1223 | 0x80070642 => {
            Err("Đã hủy cài engine hoặc từ chối quyền Administrator. Có thể bấm cài lại".into())
        }
        1618 | 0x80070652 => Err("Windows đang cài phần mềm khác. Chờ hoàn tất rồi thử lại".into()),
        other => Err(format!(
            "Bộ cài ProxiFyre thất bại (mã {other}, 0x{other:08X}). Xem log cài đặt rồi thử lại"
        )),
    }
}
pub fn same_boot(recorded: u64, current: u64) -> bool {
    recorded.abs_diff(current) < 2000
}
pub fn service_targets(command: &str, path: &str) -> bool {
    let command = command.trim().replace('/', "\\").to_ascii_lowercase();
    let path = path.replace('/', "\\").to_ascii_lowercase();
    if let Some(quoted) = command.strip_prefix('"') {
        quoted.split_once('"').is_some_and(|(exe, tail)| {
            exe == path && (tail.is_empty() || tail.starts_with(char::is_whitespace))
        })
    } else {
        command
            .strip_prefix(&path)
            .is_some_and(|tail| tail.is_empty() || tail.starts_with(char::is_whitespace))
    }
}
pub fn service_executable_path(command: &str) -> Result<PathBuf, String> {
    let command = command.trim();
    let path = if let Some(quoted) = command.strip_prefix('"') {
        quoted
            .split_once('"')
            .map(|(path, _)| path)
            .ok_or("Đường dẫn dịch vụ thiếu dấu ngoặc kép")?
    } else {
        let lower = command.to_ascii_lowercase();
        let end = lower
            .find("proxifyre.exe")
            .ok_or("Dịch vụ không trỏ tới ProxiFyre.exe")?
            + "proxifyre.exe".len();
        if !command[end..].is_empty() && !command[end..].starts_with(char::is_whitespace) {
            return Err("Đường dẫn dịch vụ không hợp lệ".into());
        }
        &command[..end]
    };
    let path = PathBuf::from(path);
    if !path.is_absolute()
        || !path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("ProxiFyre.exe"))
    {
        return Err("Dịch vụ không trỏ tới đường dẫn ProxiFyre.exe tuyệt đối".into());
    }
    Ok(path)
}

pub struct VerifiedInstaller {
    path: PathBuf,
    _file: File,
}
impl VerifiedInstaller {
    pub fn path(&self) -> &Path {
        &self.path
    }
    fn open(path: &Path, size: u64, expected: &str) -> Result<Self, String> {
        let mut options = std::fs::OpenOptions::new();
        options.read(true);
        // Keep the verified file locked against writing/replacement through the
        // complete elevated install, closing the hash-to-execution race.
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(1); // FILE_SHARE_READ only
        }
        let mut file = options.open(path).map_err(|e| e.to_string())?;
        if file.metadata().map_err(|e| e.to_string())?.len() != size {
            return Err("Kích thước bộ cài không đúng; không chạy file tải về".into());
        }
        let mut hash = Sha256::new();
        let mut buffer = [0; 65536];
        loop {
            let n = file.read(&mut buffer).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
        }
        if hex(&hash.finalize()) != expected {
            return Err("SHA-256 bộ cài không khớp bản chính thức; không chạy file tải về".into());
        }
        file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
        Ok(Self {
            path: path.into(),
            _file: file,
        })
    }
}

pub async fn acquire(
    cache: &Path,
    progress: impl Fn(u64) + Send,
) -> Result<VerifiedInstaller, String> {
    std::fs::create_dir_all(cache).map_err(|e| e.to_string())?;
    let target = cache.join(INSTALLER_NAME);
    if target.exists() {
        if let Ok(verified) = VerifiedInstaller::open(&target, INSTALLER_BYTES, INSTALLER_SHA256) {
            progress(INSTALLER_BYTES);
            return Ok(verified);
        }
        std::fs::remove_file(&target).map_err(|e| format!("Không thay được cache bộ cài: {e}"))?;
    }
    let client = reqwest::Client::builder()
        .https_only(true)
        .user_agent("RouteLab/engine-setup")
        .connect_timeout(Duration::from_secs(30))
        .timeout(Duration::from_secs(600))
        .build()
        .map_err(|e| e.to_string())?;
    download(
        &client,
        INSTALLER_URL,
        &target,
        INSTALLER_BYTES,
        INSTALLER_SHA256,
        progress,
    )
    .await
}
async fn download(
    client: &reqwest::Client,
    url: &str,
    target: &Path,
    size: u64,
    hash: &str,
    progress: impl Fn(u64) + Send,
) -> Result<VerifiedInstaller, String> {
    let part = target.with_extension(format!("{}.part", uuid::Uuid::new_v4()));
    let result = async {
        let mut response = client
            .get(url)
            .send()
            .await
            .map_err(|e| format!("Không tải được engine: {e}"))?
            .error_for_status()
            .map_err(|e| format!("GitHub trả lỗi tải engine: {e}"))?;
        if response
            .content_length()
            .is_some_and(|length| length != size)
        {
            return Err("Kích thước tải về không đúng bản engine đã kiểm chứng".into());
        }
        let mut file = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&part)
            .await
            .map_err(|e| e.to_string())?;
        let mut received = 0;
        while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
            received += chunk.len() as u64;
            if received > size {
                return Err("Bộ cài vượt kích thước cho phép".into());
            }
            file.write_all(&chunk).await.map_err(|e| e.to_string())?;
            progress(received);
        }
        file.sync_all().await.map_err(|e| e.to_string())?;
        drop(file);
        // Verify before promoting a download into the reusable cache.
        drop(VerifiedInstaller::open(&part, size, hash)?);
        tokio::fs::rename(&part, target)
            .await
            .map_err(|e| e.to_string())?;
        VerifiedInstaller::open(target, size, hash)
    }
    .await;
    if result.is_err() {
        let _ = tokio::fs::remove_file(&part).await;
    }
    result
}

pub fn install(verified: VerifiedInstaller, log: &Path) -> Result<u32, String> {
    #[cfg(windows)]
    {
        windows::install(verified, log)
    }
    #[cfg(not(windows))]
    {
        let _ = (verified, log);
        Err("Cài engine chỉ hỗ trợ Windows".into())
    }
}

#[cfg(test)]
mod tests;
