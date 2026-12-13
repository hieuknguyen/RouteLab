use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub struct ProcessIdentity {
    pub pid: u32,
    pub created_at: String,
    pub executable: String,
}
#[derive(Serialize)]
pub struct RunningApplication {
    #[serde(flatten)]
    pub identity: ProcessIdentity,
    pub name: String,
    pub window_titles: Vec<String>,
}
#[derive(Serialize)]
pub struct ApplicationList {
    pub applications: Vec<RunningApplication>,
    pub elevated: bool,
}

pub fn same_executable(a: &str, b: &str) -> bool {
    a.replace('/', "\\")
        .eq_ignore_ascii_case(&b.replace('/', "\\"))
}
pub fn routeable(executable: &str) -> bool {
    let name = executable.rsplit(['\\', '/']).next().unwrap_or("");
    executable.to_ascii_lowercase().ends_with(".exe")
        && !["routelab.exe", "proxifyre.exe", "proxifyreservice.exe"]
            .iter()
            .any(|blocked| name.eq_ignore_ascii_case(blocked))
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::{
        collections::HashMap,
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    };
    use windows_sys::Win32::{
        Foundation::{FILETIME, HWND, LPARAM},
        Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY},
        System::Threading::{
            GetCurrentProcess, GetExitCodeProcess, GetProcessTimes, OpenProcess, OpenProcessToken,
            QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
        },
        UI::WindowsAndMessaging::{
            EnumWindows, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
            IsWindowVisible,
        },
    };

    pub fn identity(pid: u32) -> Result<ProcessIdentity, String> {
        unsafe {
            let raw = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if raw.is_null() {
                return Err("Ứng dụng đã thoát hoặc RouteLab không có quyền đọc tiến trình".into());
            }
            let handle = OwnedHandle::from_raw_handle(raw);
            let mut exit = 0;
            if GetExitCodeProcess(handle.as_raw_handle(), &mut exit) == 0 || exit != 259 {
                return Err("Ứng dụng đã thoát; hãy làm mới danh sách".into());
            }
            let mut path = vec![0u16; 32768];
            let mut size = path.len() as u32;
            if QueryFullProcessImageNameW(handle.as_raw_handle(), 0, path.as_mut_ptr(), &mut size)
                == 0
            {
                return Err("Không đọc được đường dẫn ứng dụng".into());
            }
            let mut creation: FILETIME = std::mem::zeroed();
            let mut end: FILETIME = std::mem::zeroed();
            let mut kernel: FILETIME = std::mem::zeroed();
            let mut user: FILETIME = std::mem::zeroed();
            if GetProcessTimes(
                handle.as_raw_handle(),
                &mut creation,
                &mut end,
                &mut kernel,
                &mut user,
            ) == 0
            {
                return Err("Không xác minh được thời điểm khởi chạy ứng dụng".into());
            }
            let created_at = ((creation.dwHighDateTime as u64) << 32
                | creation.dwLowDateTime as u64)
                .to_string();
            Ok(ProcessIdentity {
                pid,
                created_at,
                executable: String::from_utf16_lossy(&path[..size as usize]),
            })
        }
    }

    pub fn elevated() -> bool {
        unsafe {
            let mut raw = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw) == 0 {
                return false;
            }
            let handle = OwnedHandle::from_raw_handle(raw);
            let mut elevation: TOKEN_ELEVATION = std::mem::zeroed();
            let mut returned = 0;
            GetTokenInformation(
                handle.as_raw_handle(),
                TokenElevation,
                &mut elevation as *mut _ as *mut _,
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut returned,
            ) != 0
                && elevation.TokenIsElevated != 0
        }
    }

    pub fn list() -> Result<ApplicationList, String> {
        unsafe extern "system" fn collect(hwnd: HWND, parameter: LPARAM) -> i32 {
            if IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let length = GetWindowTextLengthW(hwnd);
            if length <= 0 {
                return 1;
            }
            let mut title = vec![0u16; (length as usize + 1).min(4096)];
            let count = GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32);
            if count <= 0 {
                return 1;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == std::process::id() {
                return 1;
            }
            let windows = &mut *(parameter as *mut Vec<(u32, String)>);
            windows.push((pid, String::from_utf16_lossy(&title[..count as usize])));
            1
        }
        let mut windows = Vec::<(u32, String)>::new();
        if unsafe { EnumWindows(Some(collect), &mut windows as *mut _ as LPARAM) } == 0 {
            return Err("Không đọc được danh sách cửa sổ Windows".into());
        }
        let mut grouped = HashMap::<u32, RunningApplication>::new();
        for (pid, title) in windows {
            if let Some(application) = grouped.get_mut(&pid) {
                application.window_titles.push(title);
                continue;
            }
            let Ok(identity) = identity(pid) else {
                continue;
            };
            if !routeable(&identity.executable) {
                continue;
            }
            let name = identity
                .executable
                .rsplit(['\\', '/'])
                .next()
                .unwrap_or("")
                .to_owned();
            grouped.insert(
                pid,
                RunningApplication {
                    identity,
                    name,
                    window_titles: vec![title],
                },
            );
        }
        let mut applications: Vec<_> = grouped.into_values().collect();
        for app in &mut applications {
            app.window_titles.sort();
            app.window_titles.dedup();
        }
        applications.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then(a.identity.pid.cmp(&b.identity.pid))
        });
        Ok(ApplicationList {
            applications,
            elevated: elevated(),
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::{os::windows::process::CommandExt, process::Command};
        struct Process(std::process::Child);
        impl Drop for Process {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }

        #[test]
        fn verifies_process_start_time_and_path_and_rejects_exited_process() {
            let child = Command::new("powershell.exe")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    "Start-Sleep -Seconds 60",
                ])
                .creation_flags(0x08000000)
                .spawn()
                .unwrap();
            let mut child = Process(child);
            let selected = identity(child.0.id()).unwrap();
            assert_eq!(
                super::super::verify_selection(&selected).unwrap().pid,
                child.0.id()
            );
            let mut stale = selected.clone();
            stale.created_at = "0".into();
            assert!(super::super::verify_selection(&stale).is_err());
            stale = selected.clone();
            stale.executable.push_str(".different.exe");
            assert!(super::super::verify_selection(&stale).is_err());
            child.0.kill().unwrap();
            child.0.wait().unwrap();
            assert!(super::super::verify_selection(&selected).is_err());
            assert!(
                super::super::verify_selection(&identity(std::process::id()).unwrap()).is_err()
            );
        }

        #[test]
        fn window_list_is_readable_grouped_and_excludes_self() {
            let value = list().unwrap();
            let mut pids = std::collections::HashSet::new();
            for app in value.applications {
                assert!(pids.insert(app.identity.pid));
                assert_ne!(app.identity.pid, std::process::id());
                assert!(routeable(&app.identity.executable));
                assert!(!app.identity.created_at.is_empty());
                assert!(!app.window_titles.is_empty());
            }
        }
    }
}

pub fn verify_selection(expected: &ProcessIdentity) -> Result<ProcessIdentity, String> {
    #[cfg(windows)]
    {
        let actual = platform::identity(expected.pid)?;
        if actual.created_at != expected.created_at
            || !same_executable(&actual.executable, &expected.executable)
        {
            return Err("Tiến trình đã thay đổi; hãy làm mới và chọn lại ứng dụng".into());
        }
        if actual.pid == std::process::id() || !routeable(&actual.executable) {
            return Err("Không định tuyến RouteLab hoặc engine của chính ứng dụng".into());
        }
        Ok(actual)
    }
    #[cfg(not(windows))]
    {
        let _ = expected;
        Err("Chọn ứng dụng đang mở chỉ hỗ trợ Windows".into())
    }
}
pub fn list() -> Result<ApplicationList, String> {
    #[cfg(windows)]
    {
        platform::list()
    }
    #[cfg(not(windows))]
    {
        Err("Tính năng chỉ hỗ trợ Windows".into())
    }
}
pub fn elevated() -> bool {
    #[cfg(windows)]
    {
        platform::elevated()
    }
    #[cfg(not(windows))]
    {
        false
    }
}
