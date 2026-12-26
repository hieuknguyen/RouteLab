pub mod app_routing;
pub mod applications;
#[cfg(feature = "desktop")]
mod background;
pub mod browser;
pub mod browser_network;
#[cfg(feature = "desktop")]
mod commands;
pub mod config_lease;
pub mod engine_control;
pub mod engine_setup;
pub mod local_proxy;
pub mod model;
pub mod proxy;
pub mod routing;
pub mod store;
#[cfg(feature = "desktop")]
mod updates;
#[cfg(feature = "desktop")]
use tauri::Manager;
#[cfg(feature = "desktop")]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let root = app.path().app_local_data_dir()?;
            let store = store::Store::open(&root).map_err(std::io::Error::other)?;
            let config = store.load().map_err(std::io::Error::other)?;
            app.manage(commands::AppState::new(root, store, config));
            app.manage(updates::AppUpdater::new(
                app.package_info().version.to_string(),
            ));
            app.manage(engine_setup::EngineSetup::new(
                app.path().app_local_data_dir()?.join("engine-setup"),
            ));
            background::setup(app)?;
            updates::start_background_checks(app.handle().clone());
            engine_setup::start_automatic_setup(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            background::run_in_background,
            updates::update_status,
            updates::check_updates,
            updates::install_update,
            commands::snapshot,
            engine_setup::engine_setup_status,
            engine_setup::install_engine,
            commands::running_applications,
            commands::apply_application_proxy,
            commands::remove_application_proxy,
            commands::delete_proxy,
            commands::edit_proxy,
            commands::save_config,
            commands::check_proxy,
            commands::start_local_proxy,
            commands::stop_local_proxy,
            commands::start_profile,
            commands::stop_profile,
            commands::start_engine,
            commands::stop_engine
        ])
        .build(tauri::generate_context!())
        .expect("RouteLab failed to start")
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested { api, .. } = &event {
                if app.state::<engine_setup::EngineSetup>().busy() {
                    api.prevent_exit();
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.show();
                        let _ = window.set_focus();
                    }
                }
            }
            if matches!(event, tauri::RunEvent::Exit) {
                tauri::async_runtime::block_on(app.state::<commands::AppState>().shutdown());
            }
        });
}
