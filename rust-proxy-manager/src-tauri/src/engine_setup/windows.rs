use super::*;
use std::{
    ffi::{OsStr, OsString},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    ptr::null_mut,
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{
            GetLastError, ERROR_CANCELLED, ERROR_SERVICE_DOES_NOT_EXIST, INVALID_HANDLE_VALUE,
            WAIT_OBJECT_0,
        },
        System::{
            Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED},
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
                TH32CS_SNAPPROCESS,
            },
            Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_SUBKEY_WOW6432KEY},
            Services::{
                CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceConfigW,
                QueryServiceStatus, QUERY_SERVICE_CONFIGW, SC_HANDLE, SC_MANAGER_CONNECT,
                SERVICE_QUERY_CONFIG, SERVICE_QUERY_STATUS, SERVICE_STATUS, SERVICE_STOPPED,
            },
            SystemInformation::{
                GetNativeSystemInfo, GetSystemDirectoryW, GetTickCount64,
                PROCESSOR_ARCHITECTURE_AMD64, SYSTEM_INFO,
            },
            Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE},
        },
        UI::{
            Shell::{
                FOLDERID_ProgramFiles, SHGetKnownFolderPath, ShellExecuteExW, SEE_MASK_FLAG_NO_UI,
                SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
            },
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
};
struct Service(SC_HANDLE);
impl Drop for Service {
    fn drop(&mut self) {
        unsafe {
            CloseServiceHandle(self.0);
        }
    }
}
fn wide(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain(Some(0)).collect()
}
fn service(manager: &Service, name: &str) -> Result<Option<u32>, String> {
    unsafe {
        let raw = OpenServiceW(
            manager.0,
            wide(OsStr::new(name)).as_ptr(),
            SERVICE_QUERY_STATUS,
        );
        if raw.is_null() {
            if GetLastError() == ERROR_SERVICE_DOES_NOT_EXIST {
                return Ok(None);
            }
            return Err(format!(
                "Không kiểm tra được dịch vụ {name}: {}",
                std::io::Error::last_os_error()
            ));
        }
        let handle = Service(raw);
        let mut status = SERVICE_STATUS::default();
        if QueryServiceStatus(handle.0, &mut status) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(Some(status.dwCurrentState))
    }
}
fn service_executable(manager: &Service) -> Result<Option<PathBuf>, String> {
    unsafe {
        let raw = OpenServiceW(manager.0, w!("ProxiFyreService"), SERVICE_QUERY_CONFIG);
        if raw.is_null() {
            if GetLastError() == ERROR_SERVICE_DOES_NOT_EXIST {
                return Ok(None);
            }
            return Err("Không đọc được đường dẫn dịch vụ ProxiFyreService".into());
        }
        let handle = Service(raw);
        let mut needed = 0;
        QueryServiceConfigW(handle.0, null_mut(), 0, &mut needed);
        if needed == 0 || needed > 65536 {
            return Err("Cấu hình dịch vụ ProxiFyreService không hợp lệ".into());
        }
        let mut buffer = vec![0u64; (needed as usize).div_ceil(8)];
        let config = buffer.as_mut_ptr() as *mut QUERY_SERVICE_CONFIGW;
        if QueryServiceConfigW(handle.0, config, needed, &mut needed) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let pointer = (*config).lpBinaryPathName;
        if pointer.is_null() {
            return Err("Dịch vụ ProxiFyreService thiếu đường dẫn".into());
        }
        let mut length = 0;
        while *pointer.add(length) != 0 {
            length += 1;
        }
        let command = String::from_utf16_lossy(std::slice::from_raw_parts(pointer, length));
        service_executable_path(&command).map(Some)
    }
}
fn engine_process_running() -> Result<bool, String> {
    unsafe {
        let raw = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if raw == INVALID_HANDLE_VALUE {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let snapshot = OwnedHandle::from_raw_handle(raw);
        let mut entry = PROCESSENTRY32W::default();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = Process32FirstW(snapshot.as_raw_handle(), &mut entry);
        while found != 0 {
            let size = entry
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..size])
                .eq_ignore_ascii_case("ProxiFyre.exe")
            {
                return Ok(true);
            }
            found = Process32NextW(snapshot.as_raw_handle(), &mut entry);
        }
        Ok(false)
    }
}
pub fn inspect() -> Result<Environment, String> {
    unsafe {
        let mut info = SYSTEM_INFO::default();
        GetNativeSystemInfo(&mut info);
        let supported =
            info.Anonymous.Anonymous.wProcessorArchitecture == PROCESSOR_ARCHITECTURE_AMD64;
        let mut folder = null_mut();
        if SHGetKnownFolderPath(&FOLDERID_ProgramFiles, 0, null_mut(), &mut folder) < 0 {
            return Err("Không đọc được thư mục Program Files của Windows".into());
        }
        let mut length = 0;
        while *folder.add(length) != 0 {
            length += 1;
        }
        let mut path = PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(
            folder, length,
        )))
        .join("ProxiFyre")
        .join("ProxiFyre.exe");
        CoTaskMemFree(folder as *const _);
        let mut release = 0u32;
        let mut bytes = 4u32;
        let framework_ready = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\NET Framework Setup\\NDP\\v4\\Full"),
            w!("Release"),
            RRF_RT_REG_DWORD | RRF_SUBKEY_WOW6432KEY,
            null_mut(),
            &mut release as *mut _ as *mut _,
            &mut bytes,
        ) == 0
            && release >= 461808;
        let raw = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT);
        if raw.is_null() {
            return Err("Không đọc được Windows Service Manager".into());
        }
        let manager = Service(raw);
        let registered = service_executable(&manager)?;
        let service_conflict = registered.as_ref().is_some_and(|registered| {
            !crate::applications::same_executable(
                &registered.to_string_lossy(),
                &path.to_string_lossy(),
            )
        });
        if !path.is_file() {
            if let Some(registered) = registered {
                path = registered;
            }
        }
        let driver = service(&manager, "NDISRD")?.is_some();
        let service_active =
            service(&manager, "ProxiFyreService")?.is_some_and(|state| state != SERVICE_STOPPED);
        let mut system = [0u16; 32768];
        let n = GetSystemDirectoryW(system.as_mut_ptr(), system.len() as u32) as usize;
        if n == 0 || n >= system.len() {
            return Err("Không đọc được thư mục System32".into());
        }
        let driver_file = PathBuf::from(OsString::from_wide(&system[..n]))
            .join("drivers")
            .join("ndisrd.sys");
        let boot_time_ms = (std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_millis() as u64)
            .saturating_sub(GetTickCount64());
        let payload_complete = [
            "ProxiFyre.exe",
            "ProxiFyre.exe.config",
            "socksify.dll",
            "Newtonsoft.Json.dll",
            "NLog.dll",
            "Topshelf.dll",
        ]
        .iter()
        .all(|file| path.parent().unwrap().join(file).is_file());
        Ok(Environment {
            supported,
            framework_ready,
            driver_installed: driver && driver_file.is_file(),
            installed_path: payload_complete.then(|| path.to_string_lossy().into_owned()),
            config_exists: path.parent().unwrap().join("app-config.json").exists(),
            service_conflict,
            external_engine_running: service_active || engine_process_running()?,
            boot_time_ms,
        })
    }
}
pub fn install(verified: VerifiedInstaller, log: &Path) -> Result<u32, String> {
    unsafe {
        // This runs on a dedicated blocking thread. Shell elevation owns the UAC
        // prompt; no scripts, registry policy changes, or UAC bypass are used.
        let com = CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32);
        struct Com(bool);
        impl Drop for Com {
            fn drop(&mut self) {
                if self.0 {
                    unsafe {
                        CoUninitialize();
                    }
                }
            }
        }
        let _com = Com(com >= 0);
        let exe = wide(verified.path().as_os_str());
        let params = wide(OsStr::new(&format!(
            "/install /passive /norestart /log \"{}\"",
            log.display()
        )));
        let folder = wide(
            verified
                .path()
                .parent()
                .ok_or("Không có thư mục bộ cài")?
                .as_os_str(),
        );
        let mut info = SHELLEXECUTEINFOW::default();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
        info.lpVerb = w!("runas");
        info.lpFile = exe.as_ptr();
        info.lpParameters = params.as_ptr();
        info.lpDirectory = folder.as_ptr();
        info.nShow = SW_SHOWNORMAL;
        if ShellExecuteExW(&mut info) == 0 {
            return if GetLastError() == ERROR_CANCELLED {
                Err("Đã từ chối yêu cầu Administrator; chưa cài engine. Có thể thử lại".into())
            } else {
                Err(format!(
                    "Không chạy được bộ cài: {}",
                    std::io::Error::last_os_error()
                ))
            };
        }
        if info.hProcess.is_null() {
            return Err(
                "Windows không trả về tiến trình bộ cài; hãy kiểm tra log trước khi thử lại".into(),
            );
        }
        let process = OwnedHandle::from_raw_handle(info.hProcess);
        if WaitForSingleObject(process.as_raw_handle(), INFINITE) != WAIT_OBJECT_0 {
            return Err("Không chờ được kết quả bộ cài. Kiểm tra log cài đặt".into());
        }
        let mut code = 0;
        if GetExitCodeProcess(process.as_raw_handle(), &mut code) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        // Keep the verified file handle alive until the installer exits.
        drop(verified);
        Ok(code)
    }
}
