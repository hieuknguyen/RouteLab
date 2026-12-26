use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    Socks5,
    HttpConnect,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Proxy {
    pub id: Uuid,
    pub name: String,
    pub protocol: Protocol,
    pub host: String,
    pub port: u16,
    pub username: String,
    // Secrets are accepted by commands but never serialized to disk or returned to UI.
    #[serde(default, skip_serializing)]
    pub password: String,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Profile {
    pub id: Uuid,
    pub name: String,
    pub executable: String,
    pub proxy_id: Uuid,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub id: Uuid,
    pub executable: String,
    pub proxy_id: Uuid,
    pub enabled: bool,
    pub udp: bool,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct LocalProxy {
    pub id: Uuid,
    pub name: String,
    pub port: u16,
    pub proxy_id: Uuid,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Config {
    pub proxies: Vec<Proxy>,
    pub profiles: Vec<Profile>,
    pub rules: Vec<Rule>,
    pub engine_path: String,
    #[serde(default)]
    pub local_proxies: Vec<LocalProxy>,
}
impl Proxy {
    pub fn same_connection(&self, other: &Self) -> bool {
        self.id == other.id
            && self.protocol == other.protocol
            && self.host == other.host
            && self.port == other.port
            && self.username == other.username
            && self.password == other.password
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty()
            || self.port == 0
            || self.host.trim().is_empty()
            || self
                .host
                .chars()
                .any(|c| c.is_control() || c.is_whitespace() || "/\\@?#[]".contains(c))
            || (self.host.contains(':') && self.host.parse::<std::net::Ipv6Addr>().is_err())
        {
            return Err("Tên, host/IP hoặc port không hợp lệ".into());
        }
        if self.username.len() > 255
            || self.password.len() > 255
            || (self.username.is_empty() && !self.password.is_empty())
        {
            return Err("Thông tin xác thực không hợp lệ (tối đa 255 byte)".into());
        }
        if self.protocol == Protocol::HttpConnect && self.username.contains(':') {
            return Err("Username HTTP Basic không được chứa dấu hai chấm".into());
        }
        Ok(())
    }
    pub fn endpoint(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
    pub fn require_secret(&self) -> Result<(), String> {
        if !self.username.is_empty() && self.password.is_empty() {
            Err(format!("Nhập lại mật khẩu proxy {}", self.name))
        } else {
            Ok(())
        }
    }
}
impl Config {
    pub fn proxy(&self, id: Uuid) -> Result<&Proxy, String> {
        self.proxies
            .iter()
            .find(|p| p.id == id)
            .ok_or("Proxy không tồn tại".into())
    }
    pub fn validate(&self) -> Result<(), String> {
        let mut ids = HashSet::new();
        for p in &self.proxies {
            p.validate()?;
            if !ids.insert(p.id) {
                return Err("Proxy ID trùng".into());
            }
        }
        ids.clear();
        for p in &self.profiles {
            if !ids.insert(p.id)
                || p.name.trim().is_empty()
                || !std::path::Path::new(&p.executable).is_absolute()
                || !is_browser(&p.executable)
            {
                return Err("Profile không hợp lệ: cần Chrome, Edge hoặc Brave".into());
            }
            self.proxy(p.proxy_id)?;
        }
        ids.clear();
        let mut ports = HashSet::new();
        for local in &self.local_proxies {
            if !ids.insert(local.id) || local.name.trim().is_empty() || local.port == 0 {
                return Err("Proxy cho bot cần tên, ID duy nhất và cổng từ 1 đến 65535".into());
            }
            if !ports.insert(local.port) {
                return Err(format!("Cổng proxy cho bot {} bị trùng", local.port));
            }
            self.proxy(local.proxy_id)?;
        }
        for local in &self.local_proxies {
            let upstream = self.proxy(local.proxy_id)?;
            let loopback = upstream.host.eq_ignore_ascii_case("localhost")
                || upstream
                    .host
                    .parse::<std::net::IpAddr>()
                    .is_ok_and(|ip| ip.is_loopback());
            if loopback && ports.contains(&upstream.port) {
                return Err(
                    "Proxy đầu ra không được trỏ về cổng proxy cho bot của RouteLab".into(),
                );
            }
        }
        ids.clear();
        let mut names = HashSet::new();
        for r in &self.rules {
            if !ids.insert(r.id)
                || r.executable.trim().is_empty()
                || !r.executable.to_ascii_lowercase().ends_with(".exe")
                || !std::path::Path::new(&r.executable).is_absolute()
                || r.executable.contains('*')
                || r.executable.contains('?')
                || !crate::applications::routeable(&r.executable)
                || !names.insert(r.executable.replace('/', "\\").to_ascii_lowercase())
            {
                return Err(
                    "Rule cần đường dẫn EXE tuyệt đối, duy nhất, không phải RouteLab hoặc engine"
                        .into(),
                );
            }
            if self.proxy(r.proxy_id)?.protocol == Protocol::HttpConnect && r.udp {
                return Err("HTTP CONNECT chỉ hỗ trợ TCP; tắt UDP trong rule này".into());
            }
        }
        Ok(())
    }
}
pub fn is_browser(path: &str) -> bool {
    matches!(
        path.rsplit(['\\', '/'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "chrome.exe" | "msedge.exe" | "brave.exe"
    )
}
