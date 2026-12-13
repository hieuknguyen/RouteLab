use routelab::{
    model::{Config, Protocol, Proxy},
    proxy::{relay::Relay, upstream},
    store::Store,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use uuid::Uuid;
fn proxy(port: u16, protocol: Protocol) -> Proxy {
    Proxy {
        id: Uuid::new_v4(),
        name: "mock".into(),
        protocol,
        host: "127.0.0.1".into(),
        port,
        username: "alice".into(),
        password: "secret".into(),
    }
}
#[tokio::test]
async fn socks_auth_and_domain_relay() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let p = proxy(listener.local_addr().unwrap().port(), Protocol::Socks5);
    let server = tokio::spawn(async move {
        let (mut s, _) = listener.accept().await.unwrap();
        let mut greeting = [0; 3];
        s.read_exact(&mut greeting).await.unwrap();
        assert_eq!(greeting, [5, 1, 2]);
        s.write_all(&[5, 2]).await.unwrap();
        let mut auth = [0; 14];
        s.read_exact(&mut auth).await.unwrap();
        assert_eq!(&auth, b"\x01\x05alice\x06secret");
        s.write_all(&[1, 0]).await.unwrap();
        let mut h = [0; 4];
        s.read_exact(&mut h).await.unwrap();
        assert_eq!(h, [5, 1, 0, 3]);
        let (host, port) = upstream::read_address(&mut s, h[3]).await.unwrap();
        assert_eq!(host, "example.com");
        assert_eq!(port, 443);
        s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await.unwrap();
        let mut message = [0; 4];
        s.read_exact(&mut message).await.unwrap();
        s.write_all(&message).await.unwrap();
    });
    let relay = Relay::start(p).await.unwrap();
    let mut c = TcpStream::connect(relay.addr).await.unwrap();
    c.write_all(&[5, 1, 0]).await.unwrap();
    let mut a = [0; 2];
    c.read_exact(&mut a).await.unwrap();
    assert_eq!(a, [5, 0]);
    let mut request = vec![5, 1, 0];
    request.extend(upstream::address("example.com", 443).unwrap());
    c.write_all(&request).await.unwrap();
    let mut reply = [0; 10];
    c.read_exact(&mut reply).await.unwrap();
    assert_eq!(reply[1], 0);
    c.write_all(b"ping").await.unwrap();
    let mut answer = [0; 4];
    c.read_exact(&mut answer).await.unwrap();
    assert_eq!(&answer, b"ping");
    server.await.unwrap();
}
#[tokio::test]
async fn http_connect_auth_and_payload_not_lost() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let p = proxy(listener.local_addr().unwrap().port(), Protocol::HttpConnect);
    let server = tokio::spawn(async move {
        let (mut s, _) = listener.accept().await.unwrap();
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            request.push(s.read_u8().await.unwrap());
        }
        let request = String::from_utf8(request).unwrap();
        assert!(request.starts_with("CONNECT example.com:443 HTTP/1.1\r\n"));
        assert!(request.contains("Proxy-Authorization: Basic YWxpY2U6c2VjcmV0"));
        s.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\nhello")
            .await
            .unwrap();
    });
    let mut stream = upstream::connect(&p, "example.com", 443).await.unwrap();
    let mut msg = [0; 5];
    stream.read_exact(&mut msg).await.unwrap();
    assert_eq!(&msg, b"hello");
    server.await.unwrap();
}
#[tokio::test]
async fn rejects_auth_failure() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let p = proxy(listener.local_addr().unwrap().port(), Protocol::Socks5);
    let server = tokio::spawn(async move {
        let (mut s, _) = listener.accept().await.unwrap();
        let mut g = [0; 3];
        s.read_exact(&mut g).await.unwrap();
        s.write_all(&[5, 255]).await.unwrap();
    });
    assert!(upstream::connect(&p, "example.com", 443).await.is_err());
    server.await.unwrap();
}
#[test]
fn sqlite_never_persists_password() {
    let dir = std::env::temp_dir().join(format!("routelab-test-{}", Uuid::new_v4()));
    let store = Store::open(&dir).unwrap();
    let p = proxy(1080, Protocol::Socks5);
    let c = Config {
        proxies: vec![p],
        ..Default::default()
    };
    store.save(&c).unwrap();
    assert!(store.load().unwrap().proxies[0].password.is_empty());
    assert!(!serde_json::to_string(&c).unwrap().contains("secret"));
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn rejects_header_injection() {
    assert!(upstream::address("example.com\r\nInjected: yes", 443).is_err());
    assert!(upstream::address("::1", 443).is_ok());
}

#[test]
fn routing_rules_use_expected_endpoints() {
    use routelab::{model::Rule, routing::engine_config};
    use std::collections::HashMap;
    let dir = std::env::temp_dir().join(format!("routelab-rules-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join("example.exe");
    std::fs::write(&exe, b"mock").unwrap();
    let p = proxy(1080, Protocol::Socks5);
    let h = proxy(8080, Protocol::HttpConnect);
    let r = Rule {
        id: Uuid::new_v4(),
        executable: exe.to_string_lossy().to_string(),
        proxy_id: p.id,
        enabled: true,
        udp: true,
    };
    let c = Config {
        proxies: vec![p, h.clone()],
        rules: vec![r.clone()],
        ..Default::default()
    };
    let json = engine_config(&c, &HashMap::new()).unwrap();
    assert_eq!(json["proxies"][0]["socks5ProxyEndpoint"], "127.0.0.1:1080");
    assert_eq!(json["proxies"][0]["supportedProtocols"][1], "UDP");
    let mut c = c;
    c.rules[0].proxy_id = h.id;
    assert!(c.validate().is_err());
    c.rules[0].udp = false;
    assert!(engine_config(&c, &HashMap::new()).is_err());
    let mut local = HashMap::new();
    local.insert(r.id, "127.0.0.1:45678".parse().unwrap());
    let j = engine_config(&c, &local).unwrap();
    assert_eq!(j["proxies"][0]["socks5ProxyEndpoint"], "127.0.0.1:45678");
    assert_eq!(j["proxies"][0]["password"], "");
    assert_eq!(
        j["proxies"][0]["supportedProtocols"],
        serde_json::json!(["TCP"])
    );
    std::fs::remove_dir_all(dir).unwrap();
}
