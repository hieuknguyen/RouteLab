use crate::{
    applications::{self, ApplicationList, ProcessIdentity},
    browser::Browser,
    local_proxy::LocalProxies,
    model::{is_browser, Config, Protocol, Proxy, Rule},
    proxy::checker::{self, Check},
    routing::Engine,
    store::Store,
};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};
use tauri::State;
use tokio::sync::Mutex;
use uuid::Uuid;
#[cfg(test)]
#[path = "commands_tests.rs"]
mod tests;
pub struct AppState {
    root: PathBuf,
    store: Store,
    data: Mutex<Data>,
}
struct Data {
    config: Config,
    browsers: HashMap<Uuid, Browser>,
    engine: Option<Engine>,
    local_proxies: LocalProxies,
    updating: bool,
    installing_engine: bool,
}
impl AppState {
    pub async fn prepare_update(&self) -> Result<(), String> {
        let mut data = self.data.lock().await;
        data.refresh();
        data.ensure_available()?;
        if data.updating {
            return Err("Đang cài cập nhật".into());
        }
        if !data.local_proxies.active().is_empty()
            || !data.browsers.is_empty()
            || data.engine.is_some()
        {
            return Err(
                "Dừng tất cả cổng proxy cho bot, browser profile và engine trước khi cài cập nhật"
                    .into(),
            );
        }
        data.updating = true;
        Ok(())
    }
    pub async fn cancel_update(&self) {
        self.data.lock().await.updating = false;
    }
    pub async fn prepare_engine_install(&self) -> Result<(), String> {
        let mut data = self.data.lock().await;
        data.ensure_available()?;
        data.refresh();
        if data.engine.is_some()
            || !data.browsers.is_empty()
            || !data.local_proxies.active().is_empty()
        {
            return Err(
                "Dừng engine, Browser profiles và Proxy cho bot trước khi cài engine".into(),
            );
        }
        data.installing_engine = true;
        Ok(())
    }
    pub async fn engine_preparation_idle(&self) -> bool {
        let mut data = self.data.lock().await;
        data.refresh();
        !data.updating
            && !data.installing_engine
            && data.engine.is_none()
            && data.browsers.is_empty()
            && data.local_proxies.active().is_empty()
    }
    pub async fn finish_engine_install(&self, path: Option<String>) -> Result<(), String> {
        let mut data = self.data.lock().await;
        let result = if let Some(path) = path {
            let mut next = data.config.clone();
            next.engine_path = path;
            self.store.save(&next).map(|()| {
                data.config = next;
            })
        } else {
            Ok(())
        };
        data.installing_engine = false;
        result
    }
    pub async fn shutdown(&self) {
        let mut data = self.data.lock().await;
        // Hiding the window never enters this path. Actual exit releases relays
        // and stops the managed engine (including its temporary config file).
        data.local_proxies = LocalProxies::default();
        data.browsers.clear();
        data.engine.take();
    }
    pub fn new(root: PathBuf, store: Store, config: Config) -> Self {
        Self {
            root,
            store,
            data: Mutex::new(Data {
                config,
                browsers: HashMap::new(),
                engine: None,
                local_proxies: LocalProxies::default(),
                updating: false,
                installing_engine: false,
            }),
        }
    }
}
#[derive(Serialize)]
pub struct Running {
    id: Uuid,
    pid: u32,
    port: u16,
}
#[derive(Serialize)]
pub struct Snapshot {
    config: Config,
    running: Vec<Running>,
    engine_running: bool,
    relay_stats: HashMap<Uuid, crate::proxy::relay::RelayStats>,
    browser_ipv6: HashSet<Uuid>,
    engine_error: Option<String>,
    local_running: Vec<Uuid>,
    direct_ports: HashMap<Uuid, u16>,
}
impl Data {
    fn browser_routing_active(&self) -> bool {
        self.engine.is_some()
            && self
                .config
                .rules
                .iter()
                .any(|r| r.enabled && is_browser(&r.executable))
    }
    fn check_browser_rule_conflict(&mut self, config: &Config) -> Result<(), String> {
        if config
            .rules
            .iter()
            .any(|r| r.enabled && is_browser(&r.executable))
            && (!self.browsers.is_empty() || !self.local_proxies.active().is_empty())
        {
            return Err("Dừng Browser profiles và Proxy cho bot trước khi định tuyến Chrome/Edge/Brave qua engine".into());
        }
        Ok(())
    }
    fn ensure_available(&self) -> Result<(), String> {
        if self.installing_engine {
            Err("Đang tải/cài engine; chờ hoàn tất trước khi sửa cấu hình hoặc khởi chạy".into())
        } else if self.updating {
            Err("Đang cài cập nhật, không thể khởi chạy hoặc sửa cấu hình".into())
        } else {
            Ok(())
        }
    }
    fn refresh(&mut self) -> Option<String> {
        self.local_proxies.active();
        self.browsers.retain(|_, b| b.alive());
        if self.engine.as_mut().is_some_and(|e| !e.alive()) {
            self.engine.take();
            return Some("Engine đã thoát. Kiểm tra quyền Administrator, driver và log. Lưu lượng có thể đi trực tiếp.".into());
        }
        None
    }
    fn snapshot(&mut self) -> Snapshot {
        let engine_error = self.refresh();
        Snapshot {
            config: self.config.clone(),
            running: self
                .browsers
                .iter()
                .map(|(id, b)| Running {
                    id: *id,
                    pid: b.child.id(),
                    port: b.relay.addr.port(),
                })
                .collect(),
            engine_running: self.engine.is_some(),
            browser_ipv6: self
                .engine
                .as_ref()
                .map(|e| e.browser_ipv6.clone())
                .unwrap_or_default(),
            relay_stats: self
                .engine
                .as_ref()
                .map(Engine::relay_stats)
                .unwrap_or_default(),
            engine_error,
            local_running: self.local_proxies.active(),
            direct_ports: self.local_proxies.direct_ports(),
        }
    }
}
#[tauri::command]
pub async fn snapshot(state: State<'_, AppState>) -> Result<Snapshot, String> {
    Ok(state.data.lock().await.snapshot())
}

#[derive(Serialize)]
pub struct ApplicationProxyResult {
    snapshot: Snapshot,
    message: String,
    warning: Option<String>,
}

async fn applied_result(
    data: &mut Data,
    executable: &str,
    ip: &str,
    base: &str,
) -> ApplicationProxyResult {
    let mut warning = None;
    let network = if is_browser(executable) {
        match crate::browser_network::reconnect(executable).await {
            Ok(count) if count > 0 => " Đã yêu cầu trình duyệt kết nối lại.",
            Ok(_) => {
                warning = Some("Không tìm thấy tiến trình mạng để làm mới. Các kết nối cũ có thể vẫn dùng IP trước đó.".into());
                ""
            }
            Err(error) => {
                warning = Some(format!(
                    "Proxy đã cấu hình, nhưng chưa làm mới được kết nối trình duyệt: {error}"
                ));
                ""
            }
        }
    } else {
        ""
    };
    let snapshot = data.snapshot();
    if !snapshot.engine_running {
        warning = Some("Engine đã dừng. Ứng dụng có thể dùng mạng trực tiếp.".into());
    }
    ApplicationProxyResult { snapshot, message: format!("{base}{network} IP khi thử riêng proxy là {ip}. Proxy xoay có thể đổi IP giữa các lần kiểm tra."), warning }
}

#[tauri::command]
pub async fn running_applications() -> Result<ApplicationList, String> {
    tauri::async_runtime::spawn_blocking(applications::list)
        .await
        .map_err(|e| e.to_string())?
}

async fn start_checked_engine(
    config: &Config,
    browser_ipv6: HashSet<Uuid>,
) -> Result<Engine, String> {
    let mut engine = Engine::start(config, browser_ipv6).await?;
    engine.wait_ready(config).await?;
    Ok(engine)
}

async fn restore_engine(
    data: &mut Data,
    previous: &Config,
    old_ipv6: Option<HashSet<Uuid>>,
    error: String,
) -> String {
    let Some(old_ipv6) = old_ipv6 else {
        return error;
    };
    match start_checked_engine(previous, old_ipv6).await {
        Ok(engine) => { data.engine = Some(engine); format!("{error}. Đã khôi phục engine với cấu hình cũ.") }
        Err(rollback) => format!("{error}. Không khôi phục được engine: {rollback}. Hãy kiểm tra engine trước khi dùng ứng dụng."),
    }
}

#[tauri::command]
pub async fn apply_application_proxy(
    application: ProcessIdentity,
    proxy_id: Uuid,
    allow_restart: bool,
    state: State<'_, AppState>,
) -> Result<ApplicationProxyResult, String> {
    let mut data = state.data.lock().await;
    data.ensure_available()?;
    data.refresh();
    let selected = applications::verify_selection(&application)?;
    if !applications::elevated() {
        return Err("Mở RouteLab bằng Run as administrator để áp dụng định tuyến ứng dụng".into());
    }
    let (candidate, rule_id) =
        crate::app_routing::plan(&data.config, &selected.executable, proxy_id)?;
    data.check_browser_rule_conflict(&candidate)?;
    Engine::validate_start(&candidate)?;
    // A process/relay being alive does not establish Internet reachability.
    // Reject a bad upstream before changing the current working route.
    let checked = checker::check(candidate.proxy(proxy_id)?.clone())
        .await
        .map_err(|e| format!("Chưa áp dụng proxy mới. {e}"))?;
    let ipv6_verified = is_browser(&selected.executable)
        && checker::browser_ipv6(candidate.proxy(proxy_id)?.clone()).await;
    applications::verify_selection(&selected)?;
    if data
        .engine
        .as_ref()
        .is_some_and(|engine| engine.can_switch_tcp(rule_id, ipv6_verified))
    {
        // Persist first. With the runtime lock held, the validated relay cannot
        // be removed between this check and the infallible upstream replacement.
        state.store.save(&candidate)?;
        data.engine
            .as_ref()
            .unwrap()
            .switch_tcp(rule_id, candidate.proxy(proxy_id)?.clone());
        data.config = candidate;
        return Ok(applied_result(
            &mut data,
            &selected.executable,
            &checked.ip,
            "Đã cấu hình proxy TCP mà không khởi động lại engine.",
        )
        .await);
    }
    let old_ipv6 = data
        .engine
        .as_ref()
        .map(|engine| engine.browser_ipv6.clone());
    if old_ipv6.is_some() && !allow_restart {
        return Err("Cần khởi động lại engine để thêm hoặc thay đổi quy tắc này. Chọn cho phép khởi động lại rồi thử lại.".into());
    }
    let mut browser_ipv6 = old_ipv6.clone().unwrap_or_default();
    if ipv6_verified {
        browser_ipv6.insert(rule_id);
    } else {
        browser_ipv6.remove(&rule_id);
    }
    replace_routes(
        &mut data,
        &state.store,
        candidate,
        old_ipv6,
        Some(browser_ipv6),
    )
    .await?;
    Ok(applied_result(
        &mut data,
        &selected.executable,
        &checked.ip,
        "Đã khởi chạy engine với quy tắc TCP mới.",
    )
    .await)
}

// None means that the last active rule was removed. Never launch an empty engine.
async fn replace_routes(
    data: &mut Data,
    store: &Store,
    candidate: Config,
    old_ipv6: Option<HashSet<Uuid>>,
    next_ipv6: Option<HashSet<Uuid>>,
) -> Result<(), String> {
    let previous = data.config.clone();
    if let Some(mut old) = data.engine.take() {
        if let Err(error) = old.stop() {
            data.engine = Some(old);
            return Err(error);
        }
    }
    let mut engine = match next_ipv6 {
        Some(ipv6) => match start_checked_engine(&candidate, ipv6).await {
            Ok(engine) => Some(engine),
            Err(error) => return Err(restore_engine(data, &previous, old_ipv6, error).await),
        },
        None => None,
    };
    if let Err(error) = store.save(&candidate) {
        if let Some(mut running) = engine.take() {
            if let Err(cleanup) = running.stop() {
                return Err(format!("{error}. Không dừng được engine mới: {cleanup}. Kiểm tra ProxiFyre trước khi tiếp tục."));
            }
        }
        return Err(restore_engine(data, &previous, old_ipv6, error).await);
    }
    data.engine = engine;
    data.config = candidate;
    Ok(())
}

#[tauri::command]
pub async fn remove_application_proxy(
    rule: Rule,
    state: State<'_, AppState>,
) -> Result<Snapshot, String> {
    remove_rule(&state, rule).await
}

async fn remove_rule(state: &AppState, rule: Rule) -> Result<Snapshot, String> {
    let mut data = state.data.lock().await;
    data.ensure_available()?;
    let prior_error = data.refresh();
    let mut candidate = data.config.clone();
    let index = candidate
        .rules
        .iter()
        .position(|r| r == &rule)
        .ok_or("Quy tắc đã thay đổi hoặc đã được xóa. Hãy kiểm tra lại danh sách.")?;
    candidate.rules.remove(index);
    commit_removal(&mut data, &state.store, candidate, prior_error).await
}

#[tauri::command]
pub async fn delete_proxy(id: Uuid, state: State<'_, AppState>) -> Result<Snapshot, String> {
    delete_saved_proxy(&state, id).await
}

async fn delete_saved_proxy(state: &AppState, id: Uuid) -> Result<Snapshot, String> {
    let mut data = state.data.lock().await;
    data.ensure_available()?;
    let prior_error = data.refresh();
    data.config.proxy(id)?;
    let mut candidate = data.config.clone();
    candidate.proxies.retain(|p| p.id != id);
    candidate.profiles.retain(|p| p.proxy_id != id);
    candidate.local_proxies.retain(|p| p.proxy_id != id);
    candidate.rules.retain(|r| r.proxy_id != id);
    commit_removal(&mut data, &state.store, candidate, prior_error).await
}

async fn commit_removal(
    data: &mut Data,
    store: &Store,
    candidate: Config,
    prior_error: Option<String>,
) -> Result<Snapshot, String> {
    candidate.validate()?;
    let previous = data.config.clone();
    let reload = data.engine.is_some()
        && previous
            .rules
            .iter()
            .any(|r| r.enabled && !candidate.rules.iter().any(|next| next.id == r.id));
    if reload {
        let old_ipv6 = data.engine.as_ref().map(|e| e.browser_ipv6.clone());
        let next_ipv6 = if candidate.rules.iter().any(|r| r.enabled) {
            Engine::validate_start(&candidate)?;
            let mut verified = old_ipv6.clone().unwrap_or_default();
            verified.retain(|id| candidate.rules.iter().any(|r| r.enabled && r.id == *id));
            Some(verified)
        } else {
            None
        };
        replace_routes(data, store, candidate, old_ipv6, next_ipv6).await?;
    } else {
        store.save(&candidate)?;
        data.config = candidate;
    }

    // Clients launched with a fixed local SOCKS endpoint still need that
    // endpoint for their current session. No direct sessions are persisted.
    for proxy in previous
        .proxies
        .iter()
        .filter(|p| !data.config.proxies.iter().any(|next| next.id == p.id))
    {
        data.local_proxies.detach_proxy(proxy.id);
        for profile in previous.profiles.iter().filter(|p| p.proxy_id == proxy.id) {
            if let Some(browser) = data.browsers.get(&profile.id) {
                browser.relay.use_direct();
            }
        }
    }
    if reload {
        refresh_routed_browsers(data, &previous).await
    } else {
        let mut snapshot = data.snapshot();
        snapshot.engine_error = snapshot.engine_error.or(prior_error);
        Ok(snapshot)
    }
}

async fn refresh_routed_browsers(data: &mut Data, previous: &Config) -> Result<Snapshot, String> {
    // Refresh only browsers affected by the transition, including ones that
    // could have opened direct connections while the engine was restarting.
    let mut warnings = Vec::new();
    for app in previous.rules.iter().filter(|r| r.enabled) {
        if is_browser(&app.executable) {
            if let Err(error) = crate::browser_network::reconnect(&app.executable).await {
                warnings.push(error);
            }
        }
    }
    let mut snapshot = data.snapshot();
    if !warnings.is_empty() && snapshot.engine_error.is_none() {
        snapshot.engine_error = Some(format!("Đã lưu thay đổi. {}", warnings.join(" ")));
    }
    Ok(snapshot)
}

#[tauri::command]
pub async fn edit_proxy(proxy: Proxy, state: State<'_, AppState>) -> Result<Snapshot, String> {
    edit_saved_proxy(&state, proxy).await
}

async fn edit_saved_proxy(state: &AppState, mut proxy: Proxy) -> Result<Snapshot, String> {
    let mut data = state.data.lock().await;
    data.ensure_available()?;
    let prior_error = data.refresh();
    let previous = data.config.clone();
    let old = previous.proxy(proxy.id)?;
    if proxy.password.is_empty()
        && proxy.username == old.username
        && proxy.host == old.host
        && proxy.port == old.port
        && proxy.protocol == old.protocol
    {
        proxy.password.clone_from(&old.password);
    }
    let changed = !proxy.same_connection(old);
    let mut candidate = previous.clone();
    let entry = candidate
        .proxies
        .iter_mut()
        .find(|p| p.id == proxy.id)
        .ok_or("Proxy không tồn tại")?;
    *entry = proxy.clone();
    if proxy.protocol == Protocol::HttpConnect {
        for rule in candidate
            .rules
            .iter_mut()
            .filter(|r| r.proxy_id == proxy.id)
        {
            rule.udp = false;
        }
    }
    candidate.validate()?;
    data.local_proxies.validate_change(&candidate)?;
    let rules: Vec<_> = previous
        .rules
        .iter()
        .filter(|r| data.engine.is_some() && r.enabled && r.proxy_id == proxy.id)
        .collect();
    let profiles: Vec<_> = previous
        .profiles
        .iter()
        .filter(|p| p.proxy_id == proxy.id && data.browsers.contains_key(&p.id))
        .collect();
    let ports = data.local_proxies.active();
    let live_port = previous
        .local_proxies
        .iter()
        .any(|p| p.proxy_id == proxy.id && ports.contains(&p.id));
    if changed && (live_port || !profiles.is_empty() || !rules.is_empty()) {
        checker::check(proxy.clone())
            .await
            .map_err(|e| format!("Chưa đổi proxy. {e}"))?;
    }
    let ipv6 = changed
        && rules.iter().any(|r| {
            is_browser(&r.executable) && (!r.udp || proxy.protocol == Protocol::HttpConnect)
        })
        && checker::browser_ipv6(proxy.clone()).await;
    let reload = changed
        && data.engine.as_ref().is_some_and(|engine| {
            rules
                .iter()
                .any(|r| r.udp || !engine.can_switch_tcp(r.id, ipv6 && is_browser(&r.executable)))
        });
    if reload {
        Engine::validate_start(&candidate)?;
        let old_ipv6 = data.engine.as_ref().map(|e| e.browser_ipv6.clone());
        let mut next = old_ipv6.clone().unwrap_or_default();
        for r in &rules {
            if ipv6
                && is_browser(&r.executable)
                && (!r.udp || proxy.protocol == Protocol::HttpConnect)
            {
                next.insert(r.id);
            } else {
                next.remove(&r.id);
            }
        }
        replace_routes(&mut data, &state.store, candidate, old_ipv6, Some(next)).await?;
    } else {
        state.store.save(&candidate)?;
        data.config = candidate;
        if changed {
            if let Some(engine) = &data.engine {
                for r in rules {
                    engine.switch_tcp(r.id, proxy.clone());
                }
            }
        }
    }
    if changed {
        for profile in profiles {
            if let Some(browser) = data.browsers.get(&profile.id) {
                browser.relay.replace_proxy(proxy.clone());
            }
        }
        let Data {
            local_proxies,
            config,
            ..
        } = &mut *data;
        local_proxies.apply_config(config);
    }
    if reload {
        return refresh_routed_browsers(&mut data, &previous).await;
    }
    let mut snapshot = data.snapshot();
    snapshot.engine_error = snapshot.engine_error.or(prior_error);
    Ok(snapshot)
}
#[tauri::command]
pub async fn save_config(
    mut config: Config,
    state: State<'_, AppState>,
) -> Result<Snapshot, String> {
    let mut data = state.data.lock().await;
    data.ensure_available()?;
    data.refresh();
    if !data.browsers.is_empty() || data.engine.is_some() {
        return Err("Dừng profile và engine trước khi sửa cấu hình".into());
    }
    // Keep session-only password when submitting unrelated edits.
    for p in &mut config.proxies {
        if p.password.is_empty() && !p.username.is_empty() {
            if let Some(old) = data.config.proxies.iter().find(|o| {
                o.id == p.id
                    && o.username == p.username
                    && o.host == p.host
                    && o.port == p.port
                    && o.protocol == p.protocol
            }) {
                p.password = old.password.clone();
            }
        }
    }
    config.validate()?;
    data.local_proxies.validate_change(&config)?;
    state.store.save(&config)?;
    data.local_proxies.apply_config(&config);
    data.config = config;
    Ok(data.snapshot())
}
#[tauri::command]
pub async fn check_proxy(id: Uuid, state: State<'_, AppState>) -> Result<Check, String> {
    let proxy = {
        let data = state.data.lock().await;
        data.ensure_available()?;
        data.config.proxy(id)?.clone()
    };
    checker::check(proxy).await
}
#[tauri::command]
pub async fn start_local_proxy(id: Uuid, state: State<'_, AppState>) -> Result<Snapshot, String> {
    let mut data = state.data.lock().await;
    data.ensure_available()?;
    data.refresh();
    if data.browser_routing_active() {
        return Err("Dừng engine đang định tuyến trình duyệt trước khi bật Proxy cho bot".into());
    }
    let config = data.config.clone();
    data.local_proxies.start(&config, id).await?;
    Ok(data.snapshot())
}
#[tauri::command]
pub async fn stop_local_proxy(id: Uuid, state: State<'_, AppState>) -> Result<Snapshot, String> {
    let mut data = state.data.lock().await;
    data.local_proxies.stop(id).await;
    Ok(data.snapshot())
}
#[tauri::command]
pub async fn start_profile(id: Uuid, state: State<'_, AppState>) -> Result<Snapshot, String> {
    let mut data = state.data.lock().await;
    data.ensure_available()?;
    data.refresh();
    if data.browser_routing_active() {
        return Err("Dừng engine đang định tuyến trình duyệt trước khi mở Browser profile".into());
    }
    if data.browsers.contains_key(&id) {
        return Err("Profile đang chạy".into());
    }
    let p = data
        .config
        .profiles
        .iter()
        .find(|p| p.id == id)
        .cloned()
        .ok_or("Profile không tồn tại")?;
    let proxy = data.config.proxy(p.proxy_id)?.clone();
    let b = Browser::start(&p, proxy, &state.root).await?;
    data.browsers.insert(id, b);
    Ok(data.snapshot())
}
#[tauri::command]
pub async fn stop_profile(id: Uuid, state: State<'_, AppState>) -> Result<Snapshot, String> {
    let mut d = state.data.lock().await;
    if let Some(b) = d.browsers.get_mut(&id) {
        b.stop()?;
    }
    d.browsers.remove(&id);
    Ok(d.snapshot())
}
#[tauri::command]
pub async fn start_engine(state: State<'_, AppState>) -> Result<Snapshot, String> {
    let mut d = state.data.lock().await;
    d.ensure_available()?;
    d.refresh();
    let config = d.config.clone();
    d.check_browser_rule_conflict(&config)?;
    if d.engine.is_some() {
        return Err("Engine đang chạy".into());
    }
    Engine::validate_start(&config)?;
    let browser_rules: Vec<_> = config
        .rules
        .iter()
        .filter(|r| r.enabled && !r.udp && is_browser(&r.executable))
        .collect();
    let mut checked = HashMap::new();
    let mut browser_ipv6 = HashSet::new();
    for rule in &browser_rules {
        if let std::collections::hash_map::Entry::Vacant(entry) = checked.entry(rule.proxy_id) {
            let proxy = config.proxy(rule.proxy_id)?;
            checker::check(proxy.clone())
                .await
                .map_err(|e| format!("Chưa bật engine. {e}"))?;
            entry.insert(checker::browser_ipv6(proxy.clone()).await);
        }
        if checked[&rule.proxy_id] {
            browser_ipv6.insert(rule.id);
        }
    }
    let engine = start_checked_engine(&config, browser_ipv6).await?;
    d.engine = Some(engine);
    let mut warnings = Vec::new();
    for rule in browser_rules {
        if let Err(error) = crate::browser_network::reconnect(&rule.executable).await {
            warnings.push(error);
        }
    }
    let mut s = d.snapshot();
    if !s.engine_running {
        return Err(s.engine_error.unwrap_or("Engine đã thoát".into()));
    }
    if !warnings.is_empty() {
        s.engine_error = Some(warnings.join(" "));
    }
    Ok(s)
}
#[tauri::command]
pub async fn stop_engine(state: State<'_, AppState>) -> Result<Snapshot, String> {
    let mut d = state.data.lock().await;
    if let Some(e) = d.engine.as_mut() {
        e.stop()?;
    }
    d.engine.take();
    Ok(d.snapshot())
}
