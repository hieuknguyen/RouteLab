use crate::{model::Proxy, proxy::relay::Relay};
use serde::Serialize;
use std::time::{Duration, Instant};
#[derive(Serialize)]
pub struct Check {
    pub ip: String,
    pub elapsed_ms: u128,
}
pub async fn check(p: Proxy) -> Result<Check, String> {
    let start = Instant::now();
    let label = p.name.clone();
    let relay = Relay::start(p).await?;
    let client = reqwest::Client::builder()
        .no_proxy()
        .proxy(reqwest::Proxy::all(format!("socks5h://{}", relay.addr)).map_err(|e| e.to_string())?)
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let body = client
        .get(format!("https://api.ipify.org/?format=json&check={}", uuid::Uuid::new_v4()))
        .send()
        .await
        .map_err(|e| if e.is_timeout() {
            format!("Hết thời gian chờ khi kiểm tra IP qua proxy {label}. Hãy kiểm tra lại proxy hoặc chọn proxy khác.")
        } else {
            format!("Không lấy được IP qua proxy {label}. Kiểm tra máy chủ, cổng, giao thức và thông tin đăng nhập. {}", e.without_url())
        })?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json::<serde_json::Value>()
        .await
        .map_err(|e| e.to_string())?;
    let ip = body
        .get("ip")
        .and_then(|v| v.as_str())
        .ok_or("Không nhận được IP")?;
    ip.parse::<std::net::IpAddr>()
        .map_err(|_| "IP không hợp lệ")?;
    Ok(Check {
        ip: ip.into(),
        elapsed_ms: start.elapsed().as_millis(),
    })
}
