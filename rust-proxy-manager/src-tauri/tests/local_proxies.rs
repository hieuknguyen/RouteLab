use routelab::{
    local_proxy::LocalProxies,
    model::{Config, LocalProxy, Protocol, Proxy},
    proxy::{relay::Relay, upstream},
    store::Store,
};
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    task::JoinHandle,
    time::timeout,
};
use uuid::Uuid;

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
        name: format!("proxy-{marker}"),
        protocol: Protocol::Socks5,
        host: "127.0.0.1".into(),
        port: listener.local_addr().unwrap().port(),
        username: String::new(),
        password: String::new(),
    };
    let task = tokio::spawn(async move {
        let mut jobs = tokio::task::JoinSet::new();
        loop {
            tokio::select! {
                accepted = listener.accept() => {
                    let (mut socket, _) = accepted.unwrap();
                    jobs.spawn(async move {
                        let mut greeting = [0; 3];
                        socket.read_exact(&mut greeting).await.unwrap();
                        assert_eq!(greeting, [5, 1, 0]);
                        socket.write_all(&[5, 0]).await.unwrap();
                        let mut header = [0; 4];
                        socket.read_exact(&mut header).await.unwrap();
                        let (host, port) = upstream::read_address(&mut socket, header[3]).await.unwrap();
                        assert_eq!((host.as_str(), port), ("example.com", 443));
                        socket.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await.unwrap();
                        socket.write_all(&[marker]).await.unwrap();
                        let mut buffer = [0; 32];
                        while let Ok(n) = socket.read(&mut buffer).await {
                            if n == 0 { break; }
                            if socket.write_all(&buffer[..n]).await.is_err() { break; }
                        }
                    });
                }
                result = jobs.join_next(), if !jobs.is_empty() => { result.unwrap().unwrap(); }
            }
        }
    });
    MockProxy { proxy, task }
}
async fn connect(port: u16) -> TcpStream {
    timeout(Duration::from_secs(5), async {
        let mut socket = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))
            .await
            .unwrap();
        socket.write_all(&[5, 1, 0]).await.unwrap();
        let mut method = [0; 2];
        socket.read_exact(&mut method).await.unwrap();
        assert_eq!(method, [5, 0]);
        let mut request = vec![5, 1, 0];
        request.extend(upstream::address("example.com", 443).unwrap());
        socket.write_all(&request).await.unwrap();
        let mut reply = [0; 10];
        socket.read_exact(&mut reply).await.unwrap();
        assert_eq!(reply[1], 0);
        socket
    })
    .await
    .expect("Local proxy handshake timed out")
}
async fn read_byte(socket: &mut TcpStream) -> u8 {
    timeout(Duration::from_secs(5), socket.read_u8())
        .await
        .unwrap()
        .unwrap()
}
fn config(proxy: Proxy, port: u16) -> Config {
    Config {
        local_proxies: vec![LocalProxy {
            id: Uuid::new_v4(),
            name: "selenium_chrome_profile".into(),
            port,
            proxy_id: proxy.id,
        }],
        proxies: vec![proxy],
        ..Default::default()
    }
}

#[tokio::test]
async fn fixed_port_reports_conflicts_and_can_restart_after_stop() {
    let mock = mock_proxy(b'A').await;
    let occupied = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = occupied.local_addr().unwrap().port();
    let config = config(mock.proxy.clone(), port);
    let id = config.local_proxies[0].id;
    let mut manager = LocalProxies::default();
    let error = manager.start(&config, id).await.unwrap_err();
    assert!(error.contains(&format!("127.0.0.1:{port}")));
    assert!(manager.active().is_empty());
    drop(occupied);
    manager.start(&config, id).await.unwrap();
    assert_eq!(manager.active(), vec![id]);
    assert!(manager.start(&config, id).await.is_err());
    let mut socket = connect(port).await;
    assert_eq!(read_byte(&mut socket).await, b'A');
    socket.write_all(b"ping").await.unwrap();
    let mut echo = [0; 4];
    timeout(Duration::from_secs(5), socket.read_exact(&mut echo))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&echo, b"ping");
    manager.stop(id).await;
    assert!(manager.active().is_empty());
    let ended = timeout(Duration::from_secs(5), socket.read_u8())
        .await
        .unwrap();
    assert!(ended.is_err(), "Stopping must close an existing tunnel");
    assert!(TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))
        .await
        .is_err());
    manager.start(&config, id).await.unwrap();
    let mut socket = connect(port).await;
    assert_eq!(read_byte(&mut socket).await, b'A');
    manager.stop(id).await;
}

#[tokio::test]
async fn switching_upstream_keeps_port_and_closes_old_tunnels() {
    let a = mock_proxy(b'A').await;
    let b = mock_proxy(b'B').await;
    let reservation = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut config = config(a.proxy.clone(), reservation.local_addr().unwrap().port());
    let id = config.local_proxies[0].id;
    let port = config.local_proxies[0].port;
    config.proxies.push(b.proxy.clone());
    drop(reservation);
    let mut manager = LocalProxies::default();
    manager.start(&config, id).await.unwrap();
    let mut old_socket = connect(port).await;
    assert_eq!(read_byte(&mut old_socket).await, b'A');
    config.local_proxies[0].proxy_id = b.proxy.id;
    config.validate().unwrap();
    manager.validate_change(&config).unwrap();
    manager.apply_config(&config);
    assert!(timeout(Duration::from_secs(5), old_socket.read_u8())
        .await
        .unwrap()
        .is_err());
    let mut new_socket = connect(port).await;
    assert_eq!(read_byte(&mut new_socket).await, b'B');
    manager.stop(id).await;
}

#[tokio::test]
async fn active_port_changes_deletion_and_missing_secrets_are_rejected() {
    let mock = mock_proxy(b'A').await;
    let reservation = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let original = config(mock.proxy.clone(), reservation.local_addr().unwrap().port());
    drop(reservation);
    let id = original.local_proxies[0].id;
    let mut manager = LocalProxies::default();
    manager.start(&original, id).await.unwrap();
    let mut next = original.clone();
    next.local_proxies[0].port = if next.local_proxies[0].port == 65535 {
        10801
    } else {
        next.local_proxies[0].port + 1
    };
    assert!(manager.validate_change(&next).is_err());
    next = original.clone();
    next.local_proxies.clear();
    assert!(manager.validate_change(&next).is_err());
    next = original.clone();
    next.proxies[0].username = "alice".into();
    assert!(manager.validate_change(&next).is_err());
    let mut socket = connect(original.local_proxies[0].port).await;
    assert_eq!(read_byte(&mut socket).await, b'A');
    manager.stop(id).await;
    assert!(manager.start(&next, id).await.is_err());
}

#[tokio::test]
async fn multiple_bots_remain_isolated_when_one_changes_proxy() {
    let a = mock_proxy(b'A').await;
    let b = mock_proxy(b'B').await;
    let first = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let second = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut config = config(a.proxy.clone(), first.local_addr().unwrap().port());
    config.proxies.push(b.proxy.clone());
    config.local_proxies.push(LocalProxy {
        id: Uuid::new_v4(),
        name: "second bot".into(),
        port: second.local_addr().unwrap().port(),
        proxy_id: b.proxy.id,
    });
    drop(first);
    drop(second);
    let first_id = config.local_proxies[0].id;
    let second_id = config.local_proxies[1].id;
    let mut manager = LocalProxies::default();
    manager.start(&config, first_id).await.unwrap();
    manager.start(&config, second_id).await.unwrap();
    let mut first_socket = connect(config.local_proxies[0].port).await;
    let mut second_socket = connect(config.local_proxies[1].port).await;
    assert_eq!(read_byte(&mut first_socket).await, b'A');
    assert_eq!(read_byte(&mut second_socket).await, b'B');
    // Saving an unrelated edit must not interrupt either bot.
    config.local_proxies[0].name = "renamed bot".into();
    manager.validate_change(&config).unwrap();
    manager.apply_config(&config);
    first_socket.write_all(b"1").await.unwrap();
    assert_eq!(read_byte(&mut first_socket).await, b'1');
    config.local_proxies[0].proxy_id = b.proxy.id;
    manager.validate_change(&config).unwrap();
    manager.apply_config(&config);
    assert!(timeout(Duration::from_secs(5), first_socket.read_u8())
        .await
        .unwrap()
        .is_err());
    second_socket.write_all(b"2").await.unwrap();
    assert_eq!(read_byte(&mut second_socket).await, b'2');
    manager.stop(first_id).await;
    second_socket.write_all(b"3").await.unwrap();
    assert_eq!(read_byte(&mut second_socket).await, b'3');
    manager.stop(second_id).await;
}

#[tokio::test]
async fn fixed_local_socks_port_forwards_to_authenticated_http_proxy() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream = Proxy {
        id: Uuid::new_v4(),
        name: "HTTP auth".into(),
        protocol: Protocol::HttpConnect,
        host: "127.0.0.1".into(),
        port: listener.local_addr().unwrap().port(),
        username: "alice".into(),
        password: "secret".into(),
    };
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            request.push(socket.read_u8().await.unwrap());
        }
        let request = String::from_utf8(request).unwrap();
        assert!(request.starts_with("CONNECT example.com:443 HTTP/1.1\r\n"));
        assert!(request.contains("Proxy-Authorization: Basic YWxpY2U6c2VjcmV0"));
        socket.write_all(b"HTTP/1.1 200 OK\r\n\r\nH").await.unwrap();
    });
    let reservation = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = reservation.local_addr().unwrap().port();
    drop(reservation);
    let mut relay = Relay::bind(upstream, port).await.unwrap();
    assert_eq!(relay.addr.ip(), std::net::Ipv4Addr::LOCALHOST);
    let mut socket = connect(relay.addr.port()).await;
    assert_eq!(read_byte(&mut socket).await, b'H');
    timeout(Duration::from_secs(5), server)
        .await
        .unwrap()
        .unwrap();
    relay.stop().await;
}

#[tokio::test]
async fn local_config_validation_and_storage_preserve_compatibility() {
    let old: Config =
        serde_json::from_str(r#"{"proxies":[],"profiles":[],"rules":[],"engine_path":""}"#)
            .unwrap();
    assert!(old.local_proxies.is_empty());
    let mock = mock_proxy(b'A').await;
    let mut config = config(mock.proxy.clone(), 10801);
    config.proxies[0].username = "alice".into();
    config.proxies[0].password = "never-persist".into();
    let dir = std::env::temp_dir().join(format!("routelab-local-{}", Uuid::new_v4()));
    let store = Store::open(&dir).unwrap();
    store.save(&config).unwrap();
    let saved = store.load().unwrap();
    assert_eq!(saved.local_proxies[0].port, 10801);
    assert_eq!(saved.local_proxies[0].proxy_id, mock.proxy.id);
    assert!(saved.proxies[0].password.is_empty());
    assert!(!serde_json::to_string(&config)
        .unwrap()
        .contains("never-persist"));
    std::fs::remove_dir_all(dir).unwrap();
    let mut bad = config.clone();
    bad.local_proxies[0].port = 0;
    assert!(bad.validate().is_err());
    bad = config.clone();
    bad.local_proxies.push(LocalProxy {
        id: Uuid::new_v4(),
        ..bad.local_proxies[0].clone()
    });
    assert!(bad.validate().is_err());
    bad = config.clone();
    bad.local_proxies[0].proxy_id = Uuid::new_v4();
    assert!(bad.validate().is_err());
    config.proxies[0].port = 10801;
    assert!(config.validate().is_err(), "Prevent a local proxy loop");
}
