use routelab::{
    app_routing::plan,
    applications::same_executable,
    model::{Config, Protocol, Proxy},
    routing::engine_config,
};
use std::collections::HashMap;
use uuid::Uuid;

struct Fixture {
    root: std::path::PathBuf,
    config: Config,
    exe: String,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("routelab-app-test-{}", Uuid::new_v4()));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("chrome.exe");
        std::fs::write(&path, b"fixture, never executed").unwrap();
        let proxy = |name: &str, protocol| Proxy {
            id: Uuid::new_v4(),
            name: name.into(),
            protocol,
            host: "127.0.0.1".into(),
            port: 1080,
            username: "fixture".into(),
            password: "test-secret".into(),
        };
        Self {
            root,
            exe: path.to_string_lossy().into(),
            config: Config {
                proxies: vec![
                    proxy("first", Protocol::Socks5),
                    proxy("second", Protocol::HttpConnect),
                ],
                ..Default::default()
            },
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn upserts_by_verified_path_without_duplicates_or_mutating_original() {
    let f = Fixture::new();
    let (mut config, id) = plan(&f.config, &f.exe, f.config.proxies[0].id).unwrap();
    assert!(f.config.rules.is_empty());
    config.rules[0].udp = true;
    config.rules[0].enabled = false;
    let alternate = f.exe.to_uppercase().replace('\\', "/");
    assert!(same_executable(&f.exe, &alternate));
    let (next, reused) = plan(&config, &alternate, f.config.proxies[1].id).unwrap();
    assert_eq!(id, reused);
    assert_eq!(next.rules.len(), 1);
    assert_eq!(next.rules[0].proxy_id, f.config.proxies[1].id);
    assert!(next.rules[0].enabled);
    assert!(!next.rules[0].udp);
    assert!(config.rules[0].udp);
}

#[test]
fn rejects_missing_proxy_authentication_and_protected_executables() {
    let mut f = Fixture::new();
    assert!(plan(&f.config, &f.exe, Uuid::new_v4()).is_err());
    f.config.proxies[0].password.clear();
    assert!(plan(&f.config, &f.exe, f.config.proxies[0].id).is_err());
    for name in ["RouteLab.exe", "ProxiFyre.exe", "ProxiFyreService.exe"] {
        assert!(plan(
            &f.config,
            &f.root.join(name).to_string_lossy(),
            f.config.proxies[1].id
        )
        .is_err());
    }
    assert!(f.config.rules.is_empty());
}

#[test]
fn browser_tcp_rules_use_stable_local_relay_without_credentials_in_engine_config() {
    let f = Fixture::new();
    let (first, id) = plan(&f.config, &f.exe, f.config.proxies[0].id).unwrap();
    assert!(engine_config(&first, &HashMap::new()).is_err());
    let relays = HashMap::from([(id, "127.0.0.1:34567".parse().unwrap())]);
    let json = engine_config(&first, &relays).unwrap();
    let (second, _) = plan(&first, &f.exe, f.config.proxies[1].id).unwrap();
    assert_eq!(
        json,
        engine_config(&second, &relays).unwrap(),
        "Hot switch must not need a new engine config"
    );
    assert_eq!(json["proxies"][0]["appNames"][0], f.exe);
    assert_eq!(
        json["proxies"][0]["supportedProtocols"],
        serde_json::json!(["TCP"])
    );
    assert_eq!(json["proxies"][0]["socks5ProxyEndpoint"], "127.0.0.1:34567");
    assert!(!json.to_string().contains("test-secret"));
    assert!(!json["excludes"]
        .as_array()
        .unwrap()
        .contains(&serde_json::json!("chrome")));
    assert!(json["excludes"]
        .as_array()
        .unwrap()
        .contains(&serde_json::json!("routelab")));
    let bad = HashMap::from([(id, "192.0.2.1:34567".parse().unwrap())]);
    assert!(engine_config(&first, &bad).is_err());
}
