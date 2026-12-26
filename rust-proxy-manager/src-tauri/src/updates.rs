use crate::commands::AppState;
use serde::Serialize;
use std::{
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_updater::{Update, UpdaterExt};

// A cached /releases/latest/ redirect can point at the previous release.
// Vary the metadata request only. Keep artifact URLs and verification intact.
fn fresh_endpoints(config: &serde_json::Value) -> tauri_plugin_updater::Result<Vec<tauri::Url>> {
    let mut endpoints: Vec<tauri::Url> = serde_json::from_value(config["endpoints"].clone())?;
    for endpoint in &mut endpoints {
        endpoint
            .query_pairs_mut()
            .append_pair("check", &uuid::Uuid::new_v4().to_string());
    }
    Ok(endpoints)
}

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Idle,
    Checking,
    Downloading,
    Ready,
    Installing,
    UpToDate,
    Error,
}

#[derive(Clone, Serialize)]
pub struct UpdateStatus {
    current_version: String,
    phase: Phase,
    version: Option<String>,
    notes: Option<String>,
    downloaded: u64,
    total: Option<u64>,
    last_checked: Option<u64>,
    error: Option<String>,
}

struct Pending {
    update: Update,
    bytes: Arc<Vec<u8>>,
}
struct DownloadState {
    status: UpdateStatus,
    pending: Option<Pending>,
}

pub struct AppUpdater {
    operation: tokio::sync::Mutex<()>,
    state: Mutex<DownloadState>,
}

impl AppUpdater {
    pub fn new(version: String) -> Self {
        Self {
            operation: tokio::sync::Mutex::new(()),
            state: Mutex::new(DownloadState {
                status: UpdateStatus {
                    current_version: version,
                    phase: Phase::Idle,
                    version: None,
                    notes: None,
                    downloaded: 0,
                    total: None,
                    last_checked: None,
                    error: None,
                },
                pending: None,
            }),
        }
    }
    fn state(&self) -> std::sync::MutexGuard<'_, DownloadState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
    pub fn status(&self) -> UpdateStatus {
        self.state().status.clone()
    }

    pub async fn check(&self, app: &AppHandle) -> UpdateStatus {
        let Ok(_operation) = self.operation.try_lock() else {
            return self.status();
        };
        {
            let mut state = self.state();
            if matches!(state.status.phase, Phase::Ready | Phase::Installing) {
                return state.status.clone();
            }
            state.status.phase = Phase::Checking;
            state.status.error = None;
            state.status.downloaded = 0;
            state.status.total = None;
            state.status.version = None;
            state.status.notes = None;
        }
        let result = self.fetch(app).await;
        let mut state = self.state();
        state.status.last_checked = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .map(|d| d.as_secs());
        if let Err(error) = result {
            state.status.phase = Phase::Error;
            state.status.error = Some(match error {
                tauri_plugin_updater::Error::ReleaseNotFound =>
                    "GitHub chưa có bản phát hành hoặc thiếu latest.json. Ứng dụng và các proxy vẫn hoạt động bình thường.".into(),
                other => format!("Không cập nhật được từ GitHub: {other}"),
            });
            state.pending = None;
        }
        state.status.clone()
    }

    async fn fetch(&self, app: &AppHandle) -> tauri_plugin_updater::Result<()> {
        let handle = app.clone();
        let config = app
            .config()
            .plugins
            .0
            .get("updater")
            .ok_or(tauri_plugin_updater::Error::EmptyEndpoints)?;
        let updater = app
            .updater_builder()
            .endpoints(fresh_endpoints(config)?)?
            .timeout(Duration::from_secs(120))
            .on_before_exit(move || {
                tauri::async_runtime::block_on(handle.state::<AppState>().shutdown());
                handle.cleanup_before_exit();
            })
            .build()?;
        let Some(update) = updater.check().await? else {
            self.state().status.phase = Phase::UpToDate;
            return Ok(());
        };
        // Only HTTPS artifacts are accepted, in addition to Tauri's signature verification.
        if update.download_url.scheme() != "https" {
            return Err(tauri_plugin_updater::Error::InsecureTransportProtocol);
        }
        {
            let mut state = self.state();
            state.status.phase = Phase::Downloading;
            state.status.version = Some(update.version.clone());
            state.status.notes = update.body.clone();
        }
        let bytes = update
            .download(
                |chunk, total| {
                    let mut state = self.state();
                    state.status.downloaded += chunk as u64;
                    state.status.total = total;
                },
                || {},
            )
            .await?;
        // download() verifies the signature before a package becomes installable.
        let mut state = self.state();
        state.pending = Some(Pending {
            update,
            bytes: Arc::new(bytes),
        });
        state.status.phase = Phase::Ready;
        Ok(())
    }

    pub async fn install(&self, app: &AppHandle) -> Result<(), String> {
        let _operation = self
            .operation
            .try_lock()
            .map_err(|_| "Đang xử lý cập nhật, vui lòng chờ")?;
        let (update, bytes) = {
            let state = self.state();
            let pending = state
                .pending
                .as_ref()
                .ok_or("Chưa tải xong bản cập nhật đã ký")?;
            (pending.update.clone(), pending.bytes.clone())
        };
        // The runtime lock also rejects new proxy/browser starts until installation ends.
        app.state::<AppState>().prepare_update().await?;
        {
            let mut state = self.state();
            state.status.phase = Phase::Installing;
            state.status.error = None;
        }
        let result =
            tauri::async_runtime::spawn_blocking(move || update.install(bytes.as_slice())).await;
        let error = match result {
            Ok(Ok(())) => {
                app.restart();
            }
            Ok(Err(error)) => error.to_string(),
            Err(error) => error.to_string(),
        };
        app.state::<AppState>().cancel_update().await;
        let mut state = self.state();
        state.status.phase = Phase::Ready;
        state.status.error = Some(format!("Cài cập nhật thất bại: {error}"));
        Err(error)
    }
}

pub fn start_background_checks(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(3)).await;
        loop {
            app.state::<AppUpdater>().check(&app).await;
            tokio::time::sleep(Duration::from_secs(6 * 60 * 60)).await;
        }
    });
}

#[tauri::command]
pub fn update_status(updater: State<'_, AppUpdater>) -> UpdateStatus {
    updater.status()
}

#[tauri::command]
pub async fn check_updates(
    app: AppHandle,
    updater: State<'_, AppUpdater>,
) -> Result<UpdateStatus, String> {
    Ok(updater.check(&app).await)
}

#[tauri::command]
pub async fn install_update(app: AppHandle, updater: State<'_, AppUpdater>) -> Result<(), String> {
    updater.install(&app).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_check_gets_a_fresh_manifest_url_without_mutating_the_config() {
        let app: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let config = &app["plugins"]["updater"];
        let original = config["endpoints"][0].as_str().unwrap();
        let first = fresh_endpoints(config).unwrap();
        let second = fresh_endpoints(config).unwrap();
        assert_ne!(first, second);
        for mut url in first.into_iter().chain(second) {
            assert_eq!(url.scheme(), "https");
            assert_eq!(url.query_pairs().filter(|(k, _)| k == "check").count(), 1);
            url.set_query(None);
            assert_eq!(url.as_str(), original);
        }
        assert_eq!(config["requireSignedVersion"], true);
    }

    #[test]
    fn preserves_existing_queries_and_rejects_invalid_urls() {
        let config =
            serde_json::json!({"endpoints":["https://example.org/latest.json?channel=stable"]});
        let urls = fresh_endpoints(&config).unwrap();
        assert!(urls[0]
            .query()
            .unwrap()
            .starts_with("channel=stable&check="));
        assert!(fresh_endpoints(&serde_json::json!({"endpoints":["invalid"]})).is_err());
    }
}
