//! Pause the other ProxiFyre instance only while RouteLab owns packet routing.
#[cfg(windows)]
mod platform {
    use std::{
        os::windows::{
            io::{AsRawHandle, FromRawHandle, OwnedHandle},
            process::CommandExt,
        },
        path::PathBuf,
        process::{Child, Command, Stdio},
        time::{Duration, Instant},
    };
    use windows_sys::{
        core::w,
        Win32::{
            Foundation::{
                GetLastError, ERROR_SERVICE_ALREADY_RUNNING, ERROR_SERVICE_DOES_NOT_EXIST,
                ERROR_SERVICE_NOT_ACTIVE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
            },
            System::{
                Diagnostics::ToolHelp::{
                    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
                    TH32CS_SNAPPROCESS,
                },
                JobObjects::{
                    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
                    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
                    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                },
                Services::{
                    CloseServiceHandle, ControlService, OpenSCManagerW, OpenServiceW,
                    QueryServiceStatus, StartServiceW, SC_HANDLE, SC_MANAGER_CONNECT,
                    SERVICE_CONTROL_STOP, SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_START,
                    SERVICE_STATUS, SERVICE_STOP, SERVICE_STOPPED,
                },
                Threading::{
                    OpenProcess, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
                    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
                },
            },
        },
    };
    const SYNCHRONIZE: u32 = 0x00100000;
    struct Service(SC_HANDLE);
    impl Drop for Service {
        fn drop(&mut self) {
            unsafe {
                CloseServiceHandle(self.0);
            }
        }
    }
    fn change_service(start: bool) -> Result<bool, String> {
        unsafe {
            let manager = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT);
            if manager.is_null() {
                return Err(std::io::Error::last_os_error().to_string());
            }
            let manager = Service(manager);
            let handle = OpenServiceW(
                manager.0,
                w!("ProxiFyreService"),
                SERVICE_QUERY_STATUS | SERVICE_STOP | SERVICE_START,
            );
            if handle.is_null() {
                return if GetLastError() == ERROR_SERVICE_DOES_NOT_EXIST {
                    Ok(false)
                } else {
                    Err(format!(
                        "Không điều khiển được ProxiFyreService: {}",
                        std::io::Error::last_os_error()
                    ))
                };
            }
            let handle = Service(handle);
            let mut status = SERVICE_STATUS::default();
            if QueryServiceStatus(handle.0, &mut status) == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            let wanted = if start {
                SERVICE_RUNNING
            } else {
                SERVICE_STOPPED
            };
            if status.dwCurrentState == wanted {
                return Ok(false);
            }
            let result = if start {
                StartServiceW(handle.0, 0, std::ptr::null())
            } else {
                ControlService(handle.0, SERVICE_CONTROL_STOP, &mut status)
            };
            if result == 0 {
                let error = GetLastError();
                if error != ERROR_SERVICE_ALREADY_RUNNING && error != ERROR_SERVICE_NOT_ACTIVE {
                    return Err(format!(
                        "Không chuyển được trạng thái ProxiFyreService: {}",
                        std::io::Error::from_raw_os_error(error as i32)
                    ));
                }
            }
            let deadline = Instant::now() + Duration::from_secs(30);
            loop {
                if QueryServiceStatus(handle.0, &mut status) == 0 {
                    return Err(std::io::Error::last_os_error().to_string());
                }
                if status.dwCurrentState == wanted {
                    return Ok(true);
                }
                if Instant::now() >= deadline {
                    return Err("ProxiFyreService chưa chuyển trạng thái sau 30 giây".into());
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
    fn image(pid: u32, rights: u32) -> Result<(OwnedHandle, PathBuf), String> {
        unsafe {
            let raw = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | rights, 0, pid);
            if raw.is_null() {
                return Err(std::io::Error::last_os_error().to_string());
            }
            let handle = OwnedHandle::from_raw_handle(raw);
            let mut buffer = vec![0u16; 32768];
            let mut size = buffer.len() as u32;
            if QueryFullProcessImageNameW(handle.as_raw_handle(), 0, buffer.as_mut_ptr(), &mut size)
                == 0
            {
                return Err(std::io::Error::last_os_error().to_string());
            }
            use std::os::windows::ffi::OsStringExt;
            Ok((
                handle,
                PathBuf::from(std::ffi::OsString::from_wide(&buffer[..size as usize])),
            ))
        }
    }
    pub struct EngineHandover {
        service: bool,
        consoles: Vec<PathBuf>,
    }
    impl EngineHandover {
        pub fn pause() -> Result<Self, String> {
            // Validate the registered service executable before controlling it.
            crate::engine_setup::inspect()?;
            let mut lease = Self {
                service: false,
                consoles: Vec::new(),
            };
            // A service and a console cannot own packet interception concurrently.
            // The original config is still untouched at this point.
            lease.service = change_service(false)?;
            unsafe {
                let raw = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
                if raw == INVALID_HANDLE_VALUE {
                    return Err(std::io::Error::last_os_error().to_string());
                }
                let snapshot = OwnedHandle::from_raw_handle(raw);
                let mut entry = PROCESSENTRY32W::default();
                entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
                let mut found = Process32FirstW(snapshot.as_raw_handle(), &mut entry);
                let mut candidates = Vec::new();
                while found != 0 {
                    let length = entry
                        .szExeFile
                        .iter()
                        .position(|c| *c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    if String::from_utf16_lossy(&entry.szExeFile[..length])
                        .eq_ignore_ascii_case("ProxiFyre.exe")
                    {
                        candidates.push((entry.th32ProcessID, entry.th32ParentProcessID));
                    }
                    found = Process32NextW(snapshot.as_raw_handle(), &mut entry);
                }
                for (pid, parent) in candidates {
                    if image(parent, 0).is_ok_and(|(_, path)| {
                        path.file_name().is_some_and(|name| {
                            name.to_string_lossy().eq_ignore_ascii_case("routelab.exe")
                        })
                    }) {
                        return Err("Một phiên RouteLab khác đang định tuyến. Đóng phiên đó để tránh hai engine chạy cùng lúc".into());
                    }
                    let (handle, path) = match image(pid, PROCESS_TERMINATE | SYNCHRONIZE) {
                        Ok(value) => value,
                        Err(error) => {
                            return Err(format!("Không chuyển giao được engine PID {pid}: {error}"))
                        }
                    };
                    if !path.file_name().is_some_and(|name| {
                        name.to_string_lossy().eq_ignore_ascii_case("ProxiFyre.exe")
                    }) {
                        continue;
                    }
                    if TerminateProcess(handle.as_raw_handle(), 0) == 0 {
                        return Err(std::io::Error::last_os_error().to_string());
                    }
                    if WaitForSingleObject(handle.as_raw_handle(), 10000) != WAIT_OBJECT_0 {
                        return Err("Engine trước chưa dừng để chuyển giao".into());
                    }
                    lease.consoles.push(path);
                }
            }
            Ok(lease)
        }
        pub fn restore(&mut self) -> Result<(), String> {
            while let Some(path) = self.consoles.last() {
                Command::new(path)
                    .current_dir(path.parent().ok_or("Không có thư mục engine cũ")?)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .creation_flags(0x08000000)
                    .spawn()
                    .map_err(|e| format!("Không khôi phục được engine trước: {e}"))?;
                self.consoles.pop();
            }
            if self.service {
                change_service(true)?;
                self.service = false;
            }
            Ok(())
        }
    }
    impl Drop for EngineHandover {
        fn drop(&mut self) {
            let _ = self.restore();
        }
    }

    pub struct EngineJob {
        _handle: OwnedHandle,
    }
    impl EngineJob {
        pub fn contain(child: &Child) -> Result<Self, String> {
            unsafe {
                let raw = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if raw.is_null() {
                    return Err(std::io::Error::last_os_error().to_string());
                }
                let handle = OwnedHandle::from_raw_handle(raw);
                let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                if SetInformationJobObject(
                    handle.as_raw_handle(),
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const _,
                    std::mem::size_of_val(&info) as u32,
                ) == 0
                    || AssignProcessToJobObject(handle.as_raw_handle(), child.as_raw_handle()) == 0
                {
                    return Err(format!(
                        "Không tạo được vòng đời engine an toàn: {}",
                        std::io::Error::last_os_error()
                    ));
                }
                Ok(Self { _handle: handle })
            }
        }
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn job_closure_stops_only_its_owned_child() {
            let mut child = Command::new("powershell.exe")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    "Start-Sleep -Seconds 60",
                ])
                .creation_flags(0x08000000)
                .spawn()
                .unwrap();
            let job = EngineJob::contain(&child).unwrap();
            assert!(child.try_wait().unwrap().is_none());
            drop(job);
            unsafe {
                assert_eq!(
                    WaitForSingleObject(child.as_raw_handle(), 5000),
                    WAIT_OBJECT_0,
                    "Closing the job must stop its child without waiting for the 60-second command"
                );
            }
            child.wait().unwrap();
        }
    }
}
#[cfg(windows)]
pub use platform::{EngineHandover, EngineJob};
#[cfg(not(windows))]
pub struct EngineHandover;
#[cfg(not(windows))]
impl EngineHandover {
    pub fn restore(&mut self) -> Result<(), String> {
        Ok(())
    }
}
#[cfg(not(windows))]
pub struct EngineJob;
