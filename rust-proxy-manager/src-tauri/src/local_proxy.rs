use crate::{model::Config, model::Proxy, proxy::relay::Relay};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Default)]
pub struct LocalProxies {
    running: HashMap<Uuid, (Option<Proxy>, Relay)>,
}

impl LocalProxies {
    pub fn active(&mut self) -> Vec<Uuid> {
        self.running.retain(|_, (_, relay)| relay.is_running());
        self.running.keys().copied().collect()
    }

    pub async fn start(&mut self, config: &Config, id: Uuid) -> Result<(), String> {
        config.validate()?;
        self.active();
        if self.running.contains_key(&id) {
            return Err("Cổng proxy cho bot đang bật".into());
        }
        let local = config
            .local_proxies
            .iter()
            .find(|p| p.id == id)
            .ok_or("Không tìm thấy proxy cho bot")?;
        let proxy = config.proxy(local.proxy_id)?.clone();
        let relay = Relay::bind(proxy.clone(), local.port).await?;
        self.running.insert(id, (Some(proxy), relay));
        Ok(())
    }

    pub async fn stop(&mut self, id: Uuid) {
        if let Some((_, mut relay)) = self.running.remove(&id) {
            relay.stop().await;
        }
    }

    pub fn detach_proxy(&mut self, proxy_id: Uuid) {
        for (proxy, relay) in self.running.values_mut() {
            if proxy.as_ref().is_some_and(|p| p.id == proxy_id) {
                relay.use_direct();
                *proxy = None;
            }
        }
    }

    pub fn direct_ports(&self) -> HashMap<Uuid, u16> {
        self.running
            .iter()
            .filter_map(|(id, (proxy, relay))| proxy.is_none().then_some((*id, relay.addr.port())))
            .collect()
    }

    // Check before persisting, so a rejected edit cannot change saved or running state.
    pub fn validate_change(&self, config: &Config) -> Result<(), String> {
        for (id, (proxy, relay)) in &self.running {
            if proxy.is_none() {
                if config
                    .local_proxies
                    .iter()
                    .any(|local| local.id == *id || local.port == relay.addr.port())
                {
                    return Err(format!(
                        "Tắt cổng tạm {} trước khi dùng lại.",
                        relay.addr.port()
                    ));
                }
                continue;
            }
            let local = config
                .local_proxies
                .iter()
                .find(|p| p.id == *id)
                .ok_or("Tắt cổng proxy cho bot trước khi xóa")?;
            if local.port != relay.addr.port() {
                return Err("Tắt cổng proxy cho bot trước khi đổi số cổng".into());
            }
            config.proxy(local.proxy_id)?.require_secret()?;
        }
        Ok(())
    }

    // Called only after config.validate(), validate_change(), and a successful save.
    pub fn apply_config(&mut self, config: &Config) {
        for local in &config.local_proxies {
            if let Some((Some(previous), relay)) = self.running.get_mut(&local.id) {
                if let Ok(proxy) = config.proxy(local.proxy_id) {
                    if !proxy.same_connection(previous) {
                        relay.replace_proxy(proxy.clone());
                        *previous = proxy.clone();
                    }
                }
            }
        }
    }
}
