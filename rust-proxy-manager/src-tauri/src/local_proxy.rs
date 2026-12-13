use crate::{model::Config, model::Proxy, proxy::relay::Relay};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Default)]
pub struct LocalProxies {
    running: HashMap<Uuid, (Proxy, Relay)>,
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
        self.running.insert(id, (proxy, relay));
        Ok(())
    }

    pub async fn stop(&mut self, id: Uuid) {
        if let Some((_, mut relay)) = self.running.remove(&id) {
            relay.stop().await;
        }
    }

    // Check before persisting, so a rejected edit cannot change saved or running state.
    pub fn validate_change(&self, config: &Config) -> Result<(), String> {
        for (id, (_, relay)) in &self.running {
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
            if let Some((previous, relay)) = self.running.get_mut(&local.id) {
                if let Ok(proxy) = config.proxy(local.proxy_id) {
                    if proxy != previous {
                        relay.replace_proxy(proxy.clone());
                        *previous = proxy.clone();
                    }
                }
            }
        }
    }
}
