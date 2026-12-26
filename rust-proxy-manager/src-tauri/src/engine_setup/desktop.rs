use super::*;
use crate::commands::AppState;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Idle,
    Checking,
    Downloading,
    Verifying,
    Installing,
    Ready,
    RestartRequired,
    Error,
}
#[derive(Clone, Serialize)]
pub struct SetupStatus {
    phase: Phase,
    version: String,
    downloaded: u64,
    total: u64,
    message: String,
    error: Option<String>,
    log_path: Option<String>,
    environment: Option<Environment>,
}
pub struct EngineSetup {
    cache: PathBuf,
    operation: tokio::sync::Mutex<()>,
    status: Mutex<SetupStatus>,
}
impl EngineSetup {
    pub fn new(cache: PathBuf) -> Self {
        Self {
            cache,
            operation: tokio::sync::Mutex::new(()),
            status: Mutex::new(SetupStatus {
                phase: Phase::Idle,
                version: ENGINE_VERSION.into(),
                downloaded: 0,
                total: INSTALLER_BYTES,
                message: "Đang tự kiểm tra và chuẩn bị engine…".into(),
                error: None,
                log_path: None,
                environment: None,
            }),
        }
    }
    fn state(&self) -> std::sync::MutexGuard<'_, SetupStatus> {
        self.status.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn busy(&self) -> bool {
        self.operation.try_lock().is_err()
    }
    fn phase(&self, phase: Phase, message: &str) {
        let mut status = self.state();
        status.phase = phase;
        status.message = message.into();
    }
    fn reboot_pending(&self, environment: &Environment) -> bool {
        let path = self.cache.join("reboot-required.txt");
        let marker = std::fs::read_to_string(&path)
            .ok()
            .and_then(|value| value.trim().parse().ok());
        if marker.is_some_and(|boot| same_boot(boot, environment.boot_time_ms)) {
            true
        } else {
            if marker.is_some() {
                let _ = std::fs::remove_file(path);
            }
            false
        }
    }
    pub async fn status(&self) -> SetupStatus {
        if !self.busy() {
            let before = self.state().phase;
            match tauri::async_runtime::spawn_blocking(inspect).await {
                Ok(Ok(environment)) => {
                    if self.busy() || self.state().phase != before {
                        return self.state().clone();
                    }
                    let reboot = self.reboot_pending(&environment);
                    let mut status = self.state();
                    status.environment = Some(environment);
                    if reboot {
                        status.phase = Phase::RestartRequired;
                        status.message = "Windows yêu cầu khởi động lại. RouteLab sẽ tự hoàn tất khi bạn mở app sau khi khởi động lại máy".into();
                    } else if status.phase == Phase::RestartRequired {
                        status.phase = Phase::Idle;
                        status.message =
                            "Đã khởi động lại Windows; RouteLab đang tự hoàn tất chuẩn bị engine"
                                .into();
                    }
                }
                Ok(Err(error)) => {
                    let mut status = self.state();
                    status.error = Some(error);
                }
                Err(error) => {
                    self.state().error = Some(error.to_string());
                }
            }
        }
        self.state().clone()
    }
    async fn perform(&self) -> Result<Option<String>, String> {
        let environment = tauri::async_runtime::spawn_blocking(inspect)
            .await
            .map_err(|e| e.to_string())??;
        self.state().environment = Some(environment.clone());
        environment.validate()?;
        if self.reboot_pending(&environment) {
            return Err("Khởi động lại Windows trước khi hoàn tất cài engine".into());
        }
        std::fs::create_dir_all(&self.cache).map_err(|e| e.to_string())?;
        let mut options = std::fs::OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(0);
        }
        let _cache_lock = options.open(self.cache.join("install.lock")).map_err(|e| {
            format!("Một phiên RouteLab khác đang dùng bộ cài, hoặc cache không ghi được: {e}")
        })?;
        if environment.ready() {
            if !environment.external_engine_running {
                let root = PathBuf::from(environment.installed_path.as_ref().unwrap())
                    .parent()
                    .unwrap()
                    .to_path_buf();
                tauri::async_runtime::spawn_blocking(move || {
                    crate::config_lease::ConfigLease::recover_with(&root, || {
                        crate::browser_network::BrowserNetwork::recover(&root)
                    })
                })
                .await
                .map_err(|e| e.to_string())??;
            }
            return Ok(environment.installed_path);
        }
        self.phase(Phase::Downloading, "Đang tải bộ cài chính thức từ GitHub…");
        let verified = acquire(&self.cache, |downloaded| {
            self.state().downloaded = downloaded;
        })
        .await?;
        self.phase(Phase::Verifying, "Đã kiểm tra kích thước và SHA-256 bộ cài");
        // Recheck external engine/config changes before elevation or installing.
        tauri::async_runtime::spawn_blocking(inspect)
            .await
            .map_err(|e| e.to_string())??
            .validate()?;
        let log = self
            .cache
            .join(format!("setup-{}.log", uuid::Uuid::new_v4()));
        self.state().log_path = Some(log.to_string_lossy().into_owned());
        self.phase(Phase::Installing, "Chấp nhận UAC nếu Windows yêu cầu. Đang cài ProxiFyre, driver và Visual C++; có thể mất vài phút…");
        let code = tauri::async_runtime::spawn_blocking(move || {
            #[cfg(windows)]
            let _handover = crate::engine_control::EngineHandover::pause()?;
            install(verified, &log)
        })
        .await
        .map_err(|e| e.to_string())??;
        let restart = installer_result(code)?;
        if restart {
            std::fs::write(
                self.cache.join("reboot-required.txt"),
                environment.boot_time_ms.to_string(),
            )
            .map_err(|e| format!("Cần khởi động lại Windows; không lưu được trạng thái: {e}"))?;
            self.phase(Phase::RestartRequired, "Windows yêu cầu khởi động lại. RouteLab sẽ tự hoàn tất khi bạn mở app sau khi khởi động lại máy");
            return Ok(None);
        }
        let installed = tauri::async_runtime::spawn_blocking(inspect)
            .await
            .map_err(|e| e.to_string())??;
        self.state().environment = Some(installed.clone());
        installed.validate()?;
        if !installed.ready() {
            return Err("Bộ cài đã kết thúc nhưng chưa tìm thấy đầy đủ ProxiFyre/driver ở Program Files. Xem log cài đặt; chưa lưu đường dẫn engine".into());
        }
        Ok(installed.installed_path)
    }
    async fn start(&self, app: &AppHandle) -> Result<SetupStatus, String> {
        let _operation = self
            .operation
            .try_lock()
            .map_err(|_| "Đang cài engine, vui lòng chờ")?;
        let state = app.state::<AppState>();
        state.prepare_engine_install().await?;
        {
            let mut status = self.state();
            status.phase = Phase::Checking;
            status.error = None;
            status.downloaded = 0;
            status.log_path = None;
            status.message = "Đang kiểm tra Windows, engine và driver…".into();
        }
        let mut result = self.perform().await;
        let path = result.as_ref().ok().and_then(|value| value.clone());
        // Release the runtime reservation on every success/failure path. A path
        // is saved only after an actual successful environment verification.
        if let Err(error) = state.finish_engine_install(path).await {
            result = Err(format!(
                "Engine đã cài nhưng không lưu được cấu hình RouteLab: {error}"
            ));
        }
        match result {
            Ok(Some(_)) => self.phase(Phase::Ready, "Engine đã sẵn sàng. Đường dẫn được lưu tự động; cấu hình cũ sẽ được sao lưu và khôi phục khi dùng định tuyến"),
            Ok(None) => {},
            Err(error) => {
                let mut status = self.state();
                status.phase = Phase::Error;
                status.message = "Chưa chuẩn bị xong engine. Sau khi xử lý lỗi, chọn “Thử lại ngay”.".into();
                status.error = Some(error);
            },
        }
        Ok(self.state().clone())
    }
}
pub fn start_automatic_setup(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let mut failures = 0usize;
        loop {
            let setup = app.state::<EngineSetup>();
            let status = setup.status().await;
            if status.phase == Phase::RestartRequired || status.phase == Phase::Ready {
                break;
            }
            if status
                .environment
                .as_ref()
                .is_some_and(|env| !env.supported || !env.framework_ready)
            {
                break;
            }
            if !app.state::<AppState>().engine_preparation_idle().await {
                tokio::time::sleep(Duration::from_secs(5)).await;
                continue;
            }
            if let Ok(status) = setup.start(&app).await {
                if status.phase == Phase::Ready || status.phase == Phase::RestartRequired {
                    break;
                }
            }
            let delay = [15, 45, 120, 300][failures.min(3)];
            failures = failures.saturating_add(1);
            tokio::time::sleep(Duration::from_secs(delay)).await;
        }
    });
}
#[tauri::command]
pub async fn engine_setup_status(state: State<'_, EngineSetup>) -> Result<SetupStatus, String> {
    Ok(state.status().await)
}
#[tauri::command]
pub async fn install_engine(
    app: AppHandle,
    state: State<'_, EngineSetup>,
) -> Result<SetupStatus, String> {
    state.start(&app).await
}
