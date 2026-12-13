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
    let relay = Relay::start(p).await?;
    let client = reqwest::Client::builder()
        .no_proxy()
        .proxy(reqwest::Proxy::all(format!("socks5h://{}", relay.addr)).map_err(|e| e.to_string())?)
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let body = client
        .get("https://api.ipify.org?format=json")
        .send()
        .await
        .map_err(|e| format!("Kiểm tra thất bại: {e}"))?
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
