use crate::{model::Proxy, proxy::relay::Relay};
use serde::Serialize;
use std::time::{Duration, Instant};

// ProxiFyre forwards resolved IP addresses. Checking a hostname with
// socks5h alone can succeed even when the proxy rejects every IPv6 CONNECT.
pub async fn browser_ipv6(p: Proxy) -> bool {
    let Ok(relay) = Relay::start(p).await else {
        return false;
    };
    probe_ipv6(relay.addr, reqwest::Client::builder()).await
}

async fn probe_ipv6(addr: std::net::SocketAddr, builder: reqwest::ClientBuilder) -> bool {
    let Ok(proxy) = reqwest::Proxy::all(format!("socks5://{addr}")) else {
        return false;
    };
    let Ok(client) = builder
        .no_proxy()
        .proxy(proxy)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(5))
        .build()
    else {
        return false;
    };
    let url = format!(
        "https://api6.ipify.org/?format=json&check={}",
        uuid::Uuid::new_v4()
    );
    let Ok(response) = client.get(url).send().await else {
        return false;
    };
    if !response.status().is_success() {
        return false;
    }
    let Ok(body) = response.json::<serde_json::Value>().await else {
        return false;
    };
    body["ip"]
        .as_str()
        .is_some_and(|ip| ip.parse::<std::net::Ipv6Addr>().is_ok())
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn browser_probe_uses_an_ipv6_literal_and_handles_socks_rejection() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let target = "[2001:db8::1]:443".parse::<std::net::SocketAddr>().unwrap();
        let builder = reqwest::Client::builder().resolve("api6.ipify.org", target);
        let server = async {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut greeting = [0; 3];
            socket.read_exact(&mut greeting).await.unwrap();
            assert_eq!(greeting, [5, 1, 0]);
            socket.write_all(&[5, 0]).await.unwrap();
            let mut header = [0; 4];
            socket.read_exact(&mut header).await.unwrap();
            assert_eq!(header, [5, 1, 0, 4]);
            let (host, port) = crate::proxy::upstream::read_address(&mut socket, header[3])
                .await
                .unwrap();
            assert_eq!((host, port), ("2001:db8::1".into(), 443));
            socket
                .write_all(&[5, 8, 0, 1, 0, 0, 0, 0, 0, 0])
                .await
                .unwrap();
        };
        let (served, supported) = tokio::join!(
            tokio::time::timeout(Duration::from_secs(6), server),
            probe_ipv6(addr, builder)
        );
        served.unwrap();
        assert!(!supported);
    }
}
