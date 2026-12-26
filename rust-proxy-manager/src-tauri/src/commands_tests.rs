use super::*;
use crate::model::{LocalProxy, Protocol, Proxy};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::{timeout, Duration},
};

async fn fixture() -> (PathBuf, AppState, Uuid, u16) {
    let root = std::env::temp_dir().join(format!("routelab-update-test-{}", Uuid::new_v4()));
    let reservation = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = reservation.local_addr().unwrap().port();
    let proxy_id = Uuid::new_v4();
    let id = Uuid::new_v4();
    let config = Config {
        proxies: vec![Proxy {
            id: proxy_id,
            name: "offline fixture".into(),
            protocol: Protocol::Socks5,
            host: "127.0.0.1".into(),
            port: 1,
            username: "".into(),
            password: "".into(),
        }],
        local_proxies: vec![LocalProxy {
            id,
            name: "test bot".into(),
            port,
            proxy_id,
        }],
        ..Default::default()
    };
    let store = Store::open(&root).unwrap();
    drop(reservation);
    (root.clone(), AppState::new(root, store, config), id, port)
}
fn cleanup(root: PathBuf) {
    std::fs::remove_file(root.join("routelab.sqlite3")).unwrap();
    std::fs::remove_dir(root).unwrap();
}

#[tokio::test]
async fn deleting_proxy_removes_only_its_bindings_and_keeps_live_bot_connected_directly() {
    let (root, state, bot, port) = fixture().await;
    let mut data = state.data.lock().await;
    let id = data.config.proxies[0].id;
    let mut other = data.config.proxies[0].clone();
    other.id = Uuid::new_v4();
    data.config.proxies.push(other.clone());
    for proxy_id in [id, other.id] {
        data.config.profiles.push(crate::model::Profile {
            id: Uuid::new_v4(),
            name: "profile".into(),
            executable: root.join("chrome.exe").to_string_lossy().into_owned(),
            proxy_id,
        });
        data.config.rules.push(Rule {
            id: Uuid::new_v4(),
            proxy_id,
            executable: root
                .join(format!("{proxy_id}.exe"))
                .to_string_lossy()
                .into_owned(),
            enabled: proxy_id == id,
            udp: false,
        });
    }
    let config = data.config.clone();
    data.local_proxies.start(&config, bot).await.unwrap();
    drop(data);
    let snapshot = delete_saved_proxy(&state, id).await.unwrap();
    assert_eq!(snapshot.direct_ports[&bot], port);
    let saved = state.store.load().unwrap();
    assert!(saved.local_proxies.is_empty());
    assert!(saved.proxies == vec![other.clone()]);
    assert_eq!(saved.rules.len(), 1);
    assert_eq!(saved.rules[0].proxy_id, other.id);
    assert_eq!(saved.profiles.len(), 1);
    assert_eq!(saved.profiles[0].proxy_id, other.id);
    let destination = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut local = other;
    local.port = port;
    let mut client = timeout(
        Duration::from_secs(4),
        crate::proxy::upstream::connect(
            &local,
            "127.0.0.1",
            destination.local_addr().unwrap().port(),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    let (mut peer, _) = destination.accept().await.unwrap();
    peer.write_all(b"D").await.unwrap();
    assert_eq!(
        timeout(Duration::from_secs(2), client.read_u8())
            .await
            .unwrap()
            .unwrap(),
        b'D'
    );
    let mut data = state.data.lock().await;
    data.local_proxies.validate_change(&saved).unwrap();
    data.local_proxies.stop(bot).await;
    assert!(data.snapshot().direct_ports.is_empty());
    cleanup(root);
}

#[tokio::test]
async fn live_proxy_edit_retains_secret_only_for_the_same_endpoint_and_rejects_bad_upstream() {
    let (root, state, bot, _) = fixture().await;
    let mut data = state.data.lock().await;
    data.config.proxies[0].username = "fixture".into();
    data.config.proxies[0].password = "session".into();
    let config = data.config.clone();
    data.local_proxies.start(&config, bot).await.unwrap();
    drop(data);
    let mut proxy = config.proxies[0].clone();
    proxy.name = "renamed".into();
    proxy.password.clear();
    let result = edit_saved_proxy(&state, proxy.clone()).await.unwrap();
    assert_eq!(result.config.proxies[0].password, "session");
    assert_eq!(result.local_running, vec![bot]);
    let rejecting = TcpListener::bind("127.0.0.1:0").await.unwrap();
    proxy.port = rejecting.local_addr().unwrap().port();
    assert!(edit_saved_proxy(&state, proxy.clone()).await.is_err());
    proxy.password = "new".into();
    let server = tokio::spawn(async move {
        drop(rejecting.accept().await.unwrap());
    });
    assert!(
        timeout(Duration::from_secs(5), edit_saved_proxy(&state, proxy))
            .await
            .unwrap()
            .is_err()
    );
    timeout(Duration::from_secs(2), server)
        .await
        .unwrap()
        .unwrap();
    let saved = state.store.load().unwrap();
    assert_eq!(saved.proxies[0].name, "renamed");
    assert_eq!(saved.proxies[0].port, config.proxies[0].port);
    let mut data = state.data.lock().await;
    assert_eq!(data.config.proxies[0].password, "session");
    assert_eq!(data.local_proxies.active(), vec![bot]);
    data.local_proxies.stop(bot).await;
    cleanup(root);
}

#[cfg(windows)]
#[tokio::test]
async fn deleting_proxy_clears_all_its_active_engine_rules_in_one_save() {
    let (root, state, _, _) = fixture().await;
    let mut data = state.data.lock().await;
    let proxy_id = data.config.proxies[0].id;
    for name in ["first.exe", "second.exe"] {
        data.config.rules.push(Rule {
            id: Uuid::new_v4(),
            executable: root.join(name).to_string_lossy().into_owned(),
            proxy_id,
            enabled: true,
            udp: name == "second.exe",
        });
    }
    data.engine = Some(Engine::test_process());
    drop(data);
    let snapshot = delete_saved_proxy(&state, proxy_id).await.unwrap();
    assert!(!snapshot.engine_running);
    assert!(snapshot.config.rules.is_empty());
    assert!(state.store.load().unwrap().proxies.is_empty());
    cleanup(root);
}

#[tokio::test]
async fn offline_removal_preserves_shared_proxy_and_rejects_stale_selection() {
    let (root, state, bot_id, _) = fixture().await;
    let mut data = state.data.lock().await;
    let rule = Rule {
        id: Uuid::new_v4(),
        executable: root.join("msedge.exe").to_string_lossy().into_owned(),
        proxy_id: data.config.proxies[0].id,
        enabled: true,
        udp: false,
    };
    data.config.proxies[0].username = "fixture".into();
    data.config.proxies[0].password = "session".into();
    data.config.rules.push(rule.clone());
    let mut other = rule.clone();
    other.id = Uuid::new_v4();
    other.executable = root.join("other.exe").to_string_lossy().into_owned();
    data.config.rules.push(other.clone());
    state.store.save(&data.config).unwrap();
    drop(data);
    let mut stale = rule.clone();
    stale.enabled = false;
    assert!(remove_rule(&state, stale).await.is_err());
    assert_eq!(state.store.load().unwrap().rules.len(), 2);
    let result = remove_rule(&state, rule).await.unwrap();
    assert!(!result.engine_running);
    assert_eq!(result.config.proxies[0].password, "session");
    let saved = state.store.load().unwrap();
    assert!(saved.rules == vec![other]);
    assert_eq!(saved.local_proxies[0].id, bot_id);
    assert!(saved.proxies[0].password.is_empty());
    cleanup(root);
}

#[cfg(windows)]
#[tokio::test]
async fn removing_last_active_rule_stops_engine_but_keeps_disabled_rules() {
    let (root, state, _, _) = fixture().await;
    let mut data = state.data.lock().await;
    let active = Rule {
        id: Uuid::new_v4(),
        executable: root.join("test.exe").to_string_lossy().into_owned(),
        proxy_id: data.config.proxies[0].id,
        enabled: true,
        udp: false,
    };
    let mut other = active.clone();
    other.id = Uuid::new_v4();
    other.executable = root.join("other.exe").to_string_lossy().into_owned();
    other.enabled = false;
    data.config.rules = vec![active.clone(), other.clone()];
    data.engine = Some(Engine::test_process());
    drop(data);
    let result = remove_rule(&state, active).await.unwrap();
    assert!(!result.engine_running);
    assert!(state.store.load().unwrap().rules == vec![other]);
    cleanup(root);
}

#[tokio::test]
async fn update_is_rejected_without_interrupting_an_active_bot_proxy() {
    let (root, state, id, port) = fixture().await;
    {
        let mut data = state.data.lock().await;
        let config = data.config.clone();
        data.local_proxies.start(&config, id).await.unwrap();
    }
    assert!(state.prepare_update().await.is_err());
    let mut socket = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))
        .await
        .unwrap();
    socket.write_all(&[5, 1, 0]).await.unwrap();
    let mut reply = [0; 2];
    timeout(Duration::from_secs(3), socket.read_exact(&mut reply))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        reply,
        [5, 0],
        "A rejected install must leave the active proxy working"
    );
    state.data.lock().await.local_proxies.stop(id).await;
    state.prepare_update().await.unwrap();
    assert!(state.data.lock().await.ensure_available().is_err());
    state.cancel_update().await;
    assert!(state.data.lock().await.ensure_available().is_ok());
    cleanup(root);
}

#[tokio::test]
async fn only_one_install_can_reserve_the_idle_runtime_and_failure_unblocks_it() {
    let (root, state, _, _) = fixture().await;
    let (a, b) = tokio::join!(state.prepare_update(), state.prepare_update());
    assert_ne!(a.is_ok(), b.is_ok());
    assert!(state.data.lock().await.ensure_available().is_err());
    state.cancel_update().await;
    state.data.lock().await.ensure_available().unwrap();
    state.prepare_update().await.unwrap();
    state.cancel_update().await;
    cleanup(root);
}

#[tokio::test]
async fn browser_rule_conflicts_leave_active_bot_relay_unchanged() {
    let (root, state, id, port) = fixture().await;
    {
        let mut data = state.data.lock().await;
        let config = data.config.clone();
        data.local_proxies.start(&config, id).await.unwrap();
        let mut candidate = config.clone();
        candidate.rules.push(crate::model::Rule {
            id: Uuid::new_v4(),
            executable: "C:\\Apps\\chrome.exe".into(),
            proxy_id: config.proxies[0].id,
            enabled: true,
            udp: false,
        });
        assert!(data.check_browser_rule_conflict(&candidate).is_err());
        candidate.rules[0].enabled = false;
        data.check_browser_rule_conflict(&candidate).unwrap();
        candidate.rules[0].enabled = true;
        candidate.rules[0].executable = "C:\\Apps\\another.exe".into();
        data.check_browser_rule_conflict(&candidate).unwrap();
        assert!(data.config.rules.is_empty());
    }
    let mut socket = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))
        .await
        .unwrap();
    socket.write_all(&[5, 1, 0]).await.unwrap();
    let mut reply = [0; 2];
    timeout(Duration::from_secs(3), socket.read_exact(&mut reply))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(reply, [5, 0]);
    state.data.lock().await.local_proxies.stop(id).await;
    cleanup(root);
}

#[tokio::test]
async fn engine_installation_reserves_runtime_and_failure_releases_it() {
    let (root, state, _, _) = fixture().await;
    assert!(state.engine_preparation_idle().await);
    state.prepare_engine_install().await.unwrap();
    assert!(!state.engine_preparation_idle().await);
    assert!(state.data.lock().await.ensure_available().is_err());
    assert!(state.prepare_update().await.is_err());
    assert!(state.prepare_engine_install().await.is_err());
    assert!(state.data.lock().await.config.engine_path.is_empty());
    state.finish_engine_install(None).await.unwrap();
    assert!(state.engine_preparation_idle().await);
    state.data.lock().await.ensure_available().unwrap();
    assert!(state.store.load().unwrap().engine_path.is_empty());
    state.prepare_update().await.unwrap();
    assert!(state.prepare_engine_install().await.is_err());
    state.cancel_update().await;
    state.prepare_engine_install().await.unwrap();
    let engine = root.join("ProxiFyre.exe").to_string_lossy().into_owned();
    state
        .finish_engine_install(Some(engine.clone()))
        .await
        .unwrap();
    assert_eq!(state.store.load().unwrap().engine_path, engine);
    state.data.lock().await.ensure_available().unwrap();
    state.data.lock().await.config.proxies[0].name.clear();
    state.prepare_engine_install().await.unwrap();
    assert!(state
        .finish_engine_install(Some("not saved".into()))
        .await
        .is_err());
    state.data.lock().await.ensure_available().unwrap();
    assert_eq!(state.store.load().unwrap().engine_path, engine);
    cleanup(root);
}

#[tokio::test]
async fn rejected_engine_install_does_not_interrupt_an_active_bot_proxy() {
    let (root, state, id, port) = fixture().await;
    {
        let mut data = state.data.lock().await;
        let config = data.config.clone();
        data.local_proxies.start(&config, id).await.unwrap();
    }
    assert!(!state.engine_preparation_idle().await);
    assert!(state.prepare_engine_install().await.is_err());
    let mut socket = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))
        .await
        .unwrap();
    socket.write_all(&[5, 1, 0]).await.unwrap();
    let mut reply = [0; 2];
    timeout(Duration::from_secs(3), socket.read_exact(&mut reply))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(reply, [5, 0]);
    assert!(!state.data.lock().await.installing_engine);
    state.data.lock().await.local_proxies.stop(id).await;
    cleanup(root);
}
