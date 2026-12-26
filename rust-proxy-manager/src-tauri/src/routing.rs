// Adapter for an independently installed Windows Packet Filter / ProxiFyre engine.
use crate::{
    browser_network::BrowserNetwork,
    config_lease::ConfigLease,
    engine_control::{EngineHandover, EngineJob},
    model::{Config, Protocol, Proxy},
    proxy::relay::Relay,
};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    net::SocketAddr,
};
use std::{path::Path, process::Child};
use uuid::Uuid;

pub fn engine_config(config: &Config, local: &HashMap<Uuid, SocketAddr>) -> Result<Value, String> {
    engine_config_with_ipv6(config, local, &HashSet::new())
}

pub fn engine_config_with_ipv6(
    config: &Config,
    local: &HashMap<Uuid, SocketAddr>,
    browser_ipv6: &HashSet<Uuid>,
) -> Result<Value, String> {
    config.validate()?;
    let mut proxies = Vec::new();
    for rule in config.rules.iter().filter(|r| r.enabled) {
        let p = config.proxy(rule.proxy_id)?;
        p.require_secret()?;
        let (endpoint, username, password) = if !rule.udp || p.protocol == Protocol::HttpConnect {
            let addr = local
                .get(&rule.id)
                .ok_or("TCP relay cho ứng dụng chưa khởi tạo")?;
            if !addr.ip().is_loopback() || !addr.is_ipv4() {
                return Err("Relay phải là IPv4 loopback".into());
            }
            (addr.to_string(), String::new(), String::new())
        } else {
            if p.host.contains(':') {
                return Err("Engine cần SOCKS5 với IPv4 hoặc hostname".into());
            }
            (p.endpoint(), p.username.clone(), p.password.clone())
        };
        if !Path::new(&rule.executable).is_file() {
            return Err(format!("Không tìm thấy {}", rule.executable));
        }
        // ProxiFyre drops unsupported IPv6 SYNs before its local TCP listener
        // accepts them. Chromium can then try IPv4 on dual-stack sites.
        let ipv4_only = !rule.udp
            && crate::model::is_browser(&rule.executable)
            && !browser_ipv6.contains(&rule.id);
        proxies.push(json!({
            "appNames":[rule.executable],"socks5ProxyEndpoint":endpoint,
            "username":username,"password":password,"socks5Transport":"TCP",
            "supportedProtocols":if rule.udp {vec!["TCP","UDP"]}else{vec!["TCP"]},
            "supportedAddressFamilies": if ipv4_only { vec!["IPv4"] } else { vec!["IPv4","IPv6"] }
        }));
    }
    if proxies.is_empty() {
        return Err("Chưa có quy tắc ứng dụng được bật".into());
    }
    let mut excludes = vec!["routelab", "ProxiFyre", "ProxiFyreService"];
    for browser in ["chrome", "msedge", "brave"] {
        let filename = format!("{browser}.exe");
        if !config.rules.iter().filter(|r| r.enabled).any(|r| {
            r.executable
                .rsplit(['\\', '/'])
                .next()
                .is_some_and(|name| name.eq_ignore_ascii_case(&filename))
        }) {
            excludes.push(browser);
        }
    }
    Ok(
        json!({"logLevel":"Info","bypassLan":false,"proxies":proxies,
        "excludes":excludes}),
    )
}
pub struct Engine {
    pub(crate) browser_ipv6: HashSet<Uuid>,
    child: Child,
    config: Option<ConfigLease>,
    relays: HashMap<Uuid, Relay>,
    handover: Option<EngineHandover>,
    job: Option<EngineJob>,
    browser_network: Option<BrowserNetwork>,
}
impl Engine {
    #[cfg(all(test, windows))]
    pub(crate) fn test_process() -> Self {
        use std::os::windows::process::CommandExt;
        let child = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Start-Sleep -Seconds 60",
            ])
            .creation_flags(0x08000000)
            .spawn()
            .unwrap();
        Self {
            browser_ipv6: HashSet::new(),
            child,
            config: None,
            relays: HashMap::new(),
            handover: None,
            job: None,
            browser_network: None,
        }
    }
    pub fn relay_stats(&self) -> HashMap<Uuid, crate::proxy::relay::RelayStats> {
        self.relays
            .iter()
            .map(|(id, relay)| (*id, relay.stats()))
            .collect()
    }
    pub fn validate_start(c: &Config) -> Result<(), String> {
        c.validate()?;
        let exe = Path::new(&c.engine_path);
        if !exe.is_absolute()
            || !exe.is_file()
            || !exe
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|name| name.eq_ignore_ascii_case("ProxiFyre.exe"))
        {
            return Err(
                "Chọn ProxiFyre.exe trong Cài đặt engine trước khi áp dụng proxy cho ứng dụng"
                    .into(),
            );
        }
        if !c.rules.iter().any(|r| r.enabled) {
            return Err("Chưa có quy tắc ứng dụng được bật".into());
        }
        for rule in c.rules.iter().filter(|r| r.enabled) {
            c.proxy(rule.proxy_id)?.require_secret()?;
            if !Path::new(&rule.executable).is_file() {
                return Err(format!("Không tìm thấy {}", rule.executable));
            }
        }
        Ok(())
    }
    pub fn can_switch_tcp(&self, id: Uuid, ipv6_verified: bool) -> bool {
        self.browser_ipv6.contains(&id) == ipv6_verified
            && self.relays.get(&id).is_some_and(|relay| relay.is_running())
    }
    // Caller holds the runtime lock, validates the proxy, and checks can_switch_tcp.
    pub(crate) fn switch_tcp(&self, id: Uuid, proxy: Proxy) {
        self.relays[&id].replace_proxy(proxy);
    }
    pub async fn start(c: &Config, browser_ipv6: HashSet<Uuid>) -> Result<Self, String> {
        #[cfg(not(windows))]
        {
            let _ = (c, browser_ipv6);
            return Err("Engine chỉ hỗ trợ Windows".into());
        }
        #[cfg(windows)]
        {
            Self::validate_start(c)?;
            use std::{
                os::windows::process::CommandExt,
                process::{Command, Stdio},
            };
            let exe = Path::new(&c.engine_path);
            if !exe.is_absolute()
                || !exe.is_file()
                || !exe
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case("ProxiFyre.exe"))
            {
                return Err("Chọn đường dẫn ProxiFyre.exe trong thư mục portable riêng".into());
            }
            let parent = exe.parent().ok_or("Đường dẫn engine không hợp lệ")?;
            c.validate()?;
            let mut relays = HashMap::new();
            let mut endpoints = HashMap::new();
            for rule in c.rules.iter().filter(|r| r.enabled) {
                let p = c.proxy(rule.proxy_id)?;
                if !rule.udp || p.protocol == Protocol::HttpConnect {
                    let relay = Relay::start(p.clone()).await?;
                    endpoints.insert(rule.id, relay.addr);
                    relays.insert(rule.id, relay);
                }
            }
            let data = serde_json::to_string_pretty(&engine_config_with_ipv6(
                c,
                &endpoints,
                &browser_ipv6,
            )?)
            .map_err(|e| e.to_string())?;
            let handover = tokio::task::spawn_blocking(EngineHandover::pause)
                .await
                .map_err(|e| e.to_string())??;
            let config = ConfigLease::acquire(parent, data.as_bytes())?;
            let network_root = parent.to_path_buf();
            let network_config = c.clone();
            let browser_network = tokio::task::spawn_blocking(move || {
                BrowserNetwork::acquire(&network_root, &network_config)
            })
            .await
            .map_err(|e| e.to_string())??;
            let result = Command::new(exe)
                .current_dir(parent)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(0x08000000)
                .spawn();
            match result {
                Ok(mut child) => {
                    let job = match EngineJob::contain(&child) {
                        Ok(job) => job,
                        Err(error) => {
                            let _ = child.kill();
                            let _ = child.wait();
                            return Err(error);
                        }
                    };
                    Ok(Self {
                        browser_ipv6,
                        child,
                        config: Some(config),
                        relays,
                        handover: Some(handover),
                        job: Some(job),
                        browser_network: Some(browser_network),
                    })
                }
                Err(e) => {
                    drop(config);
                    Err(e.to_string())
                }
            }
        }
    }
    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
    pub async fn wait_ready(&mut self, config: &Config) -> Result<(), String> {
        if config
            .rules
            .iter()
            .any(|r| r.enabled && !r.udp && crate::model::is_browser(&r.executable))
        {
            crate::browser_network::wait_for_listeners(self.child.id(), self.relays.len()).await?;
        } else {
            tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
        }
        if !self.alive() {
            return Err("Engine đã thoát. Kiểm tra quyền Administrator, Windows Packet Filter và log ProxiFyre".into());
        }
        Ok(())
    }
    pub fn stop(&mut self) -> Result<(), String> {
        if self.alive() {
            self.child.kill().map_err(|e| e.to_string())?;
            self.child.wait().map_err(|e| e.to_string())?;
        }
        self.relays.clear();
        self.job.take();
        if let Some(config) = self.config.as_mut() {
            config.finish()?;
            self.config = None;
        }
        if let Some(handover) = self.handover.as_mut() {
            if let Some(network) = self.browser_network.as_mut() {
                network.release()?;
                self.browser_network = None;
            }
            handover.restore()?;
            self.handover = None;
        }
        Ok(())
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::proxy::upstream;
    use std::time::Duration;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::{TcpListener, TcpStream},
        task::JoinHandle,
        time::timeout,
    };

    struct MockProxy {
        proxy: Proxy,
        task: JoinHandle<()>,
    }
    impl Drop for MockProxy {
        fn drop(&mut self) {
            self.task.abort();
        }
    }
    async fn mock_proxy(marker: u8) -> MockProxy {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let proxy = Proxy {
            id: Uuid::new_v4(),
            name: format!("fixture-{marker}"),
            protocol: Protocol::HttpConnect,
            host: "127.0.0.1".into(),
            port: listener.local_addr().unwrap().port(),
            username: "".into(),
            password: "".into(),
        };
        let task = tokio::spawn(async move {
            let mut jobs = tokio::task::JoinSet::new();
            loop {
                tokio::select! {
                    accepted = listener.accept() => {
                        let (mut socket, _) = accepted.unwrap();
                        jobs.spawn(async move {
                            let mut header = Vec::new();
                            while !header.ends_with(b"\r\n\r\n") { header.push(socket.read_u8().await.unwrap()); }
                            socket.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await.unwrap();
                            socket.write_all(&[marker]).await.unwrap();
                            let mut buffer = [0; 32];
                            while let Ok(n) = socket.read(&mut buffer).await {
                                if n == 0 || socket.write_all(&buffer[..n]).await.is_err() { break; }
                            }
                        });
                    }
                    _ = jobs.join_next(), if !jobs.is_empty() => {}
                }
            }
        });
        MockProxy { proxy, task }
    }
    async fn connect(relay: &Relay) -> TcpStream {
        let proxy = Proxy {
            id: Uuid::new_v4(),
            name: "local".into(),
            protocol: Protocol::Socks5,
            host: "127.0.0.1".into(),
            port: relay.addr.port(),
            username: "".into(),
            password: "".into(),
        };
        timeout(
            Duration::from_secs(5),
            upstream::connect(&proxy, "example.com", 443),
        )
        .await
        .unwrap()
        .unwrap()
    }
    async fn byte(socket: &mut TcpStream) -> u8 {
        timeout(Duration::from_secs(5), socket.read_u8())
            .await
            .unwrap()
            .unwrap()
    }
    #[tokio::test]
    async fn rejected_tunnel_counts_as_failed_only() {
        let upstream = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let proxy = Proxy {
            id: Uuid::new_v4(),
            name: "reject".into(),
            protocol: Protocol::HttpConnect,
            host: "127.0.0.1".into(),
            port: upstream.local_addr().unwrap().port(),
            username: "".into(),
            password: "".into(),
        };
        let relay = Relay::start(proxy).await.unwrap();
        let mut client = TcpStream::connect(relay.addr).await.unwrap();
        client
            .write_all(&[5, 1, 0, 5, 1, 0, 1, 192, 0, 2, 1, 1, 187])
            .await
            .unwrap();
        let (mut server, _) = timeout(Duration::from_secs(5), upstream.accept())
            .await
            .unwrap()
            .unwrap();
        server
            .write_all(b"HTTP/1.1 403 Forbidden\r\n\r\n")
            .await
            .unwrap();
        let mut response = Vec::new();
        timeout(Duration::from_secs(5), client.read_to_end(&mut response))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(&response[..4], &[5, 0, 5, 1]);
        assert_eq!(relay.stats().connected, 0);
        assert_eq!(relay.stats().failed, 1);
    }
    #[tokio::test]
    async fn switching_one_application_keeps_engine_and_other_application_tunnels() {
        let a = mock_proxy(b'A').await;
        let b = mock_proxy(b'B').await;
        let ids = [Uuid::new_v4(), Uuid::new_v4()];
        let first = Relay::start(a.proxy.clone()).await.unwrap();
        let second = Relay::start(a.proxy.clone()).await.unwrap();
        let first_addr = first.addr;
        // A harmless owned child stands in for the engine. No driver is invoked.
        let mut engine = Engine::test_process();
        let pid = engine.child.id();
        engine.browser_ipv6.insert(ids[1]);
        engine.relays = HashMap::from([(ids[0], first), (ids[1], second)]);
        let mut changed = connect(&engine.relays[&ids[0]]).await;
        let mut unchanged = connect(&engine.relays[&ids[1]]).await;
        assert_eq!(byte(&mut changed).await, b'A');
        assert_eq!(byte(&mut unchanged).await, b'A');
        assert_eq!(engine.relay_stats()[&ids[0]].connected, 1);
        assert!(engine.can_switch_tcp(ids[0], false));
        assert!(!engine.can_switch_tcp(ids[0], true));
        assert!(engine.can_switch_tcp(ids[1], true));
        assert!(!engine.can_switch_tcp(ids[1], false));
        engine.switch_tcp(ids[0], b.proxy.clone());
        assert_eq!(engine.relay_stats()[&ids[0]].connected, 0);
        assert_eq!(engine.relay_stats()[&ids[1]].connected, 1);
        assert_eq!(engine.child.id(), pid);
        assert!(engine.alive());
        assert_eq!(engine.relays[&ids[0]].addr, first_addr);
        assert!(timeout(Duration::from_secs(5), changed.read_u8())
            .await
            .unwrap()
            .is_err());
        unchanged.write_all(b"x").await.unwrap();
        assert_eq!(byte(&mut unchanged).await, b'x');
        let mut fresh = connect(&engine.relays[&ids[0]]).await;
        assert_eq!(byte(&mut fresh).await, b'B');
        assert_eq!(engine.relay_stats()[&ids[0]].connected, 1);
        engine.stop().unwrap();
    }
}
