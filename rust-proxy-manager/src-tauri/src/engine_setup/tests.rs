use super::*;
use tokio::{
    io::AsyncWriteExt,
    net::TcpListener,
    time::{timeout, Duration},
};
struct Folder(PathBuf);
impl Folder {
    fn new() -> Self {
        let path =
            std::env::temp_dir().join(format!("routelab-engine-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn only_known_success_and_restart_codes_are_accepted() {
    assert_eq!(installer_result(0), Ok(false));
    assert_eq!(installer_result(3010), Ok(true));
    assert_eq!(installer_result(1641), Ok(true));
    for code in [
        1602, 1223, 1618, 0x80070642, 0x80070652, 1, 1603, 0x80070643,
    ] {
        assert!(installer_result(code).is_err());
    }
    assert!(same_boot(100_000, 100_100));
    assert!(!same_boot(100_000, 160_000));
    let exe = "C:\\Program Files\\ProxiFyre\\ProxiFyre.exe";
    assert!(service_targets(&format!("\"{exe}\" run"), exe));
    assert!(service_targets(&exe.to_uppercase(), exe));
    assert!(!service_targets(&format!("{exe}.other.exe"), exe));
    assert!(!service_targets("C:\\Another\\ProxiFyre.exe", exe));
    #[cfg(windows)]
    {
        assert_eq!(
            service_executable_path(&format!("\"{exe}\" run")).unwrap(),
            PathBuf::from(exe)
        );
        assert_eq!(
            service_executable_path(&format!("{exe} run")).unwrap(),
            PathBuf::from(exe)
        );
        assert!(service_executable_path("C:\\other.exe run").is_err());
        assert!(service_executable_path("ProxiFyre.exe run").is_err());
    }
}
#[test]
fn prerequisites_and_conflicts_are_checked_before_installation() {
    let mut environment = Environment::default();
    assert!(environment.validate().is_err());
    environment.supported = true;
    assert!(environment.validate().is_err());
    environment.framework_ready = true;
    environment.validate().unwrap();
    assert!(!environment.ready());
    environment.external_engine_running = true;
    environment.validate().unwrap();
    environment.external_engine_running = false;
    environment.service_conflict = true;
    environment.validate().unwrap();
    environment.service_conflict = false;
    environment.config_exists = true;
    environment.validate().unwrap();
    environment.config_exists = false;
    environment.driver_installed = true;
    assert!(!environment.ready());
    environment.installed_path = Some("fixture.exe".into());
    assert!(environment.ready());
}
#[test]
fn verifier_rejects_modified_truncated_or_replaced_installers() {
    assert_eq!(
        hex(&Sha256::digest(b"abc")),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let folder = Folder::new();
    let path = folder.0.join("fixture.exe");
    let bytes = b"mock package, never executed";
    let hash = hex(&Sha256::digest(bytes));
    std::fs::write(&path, bytes).unwrap();
    let verified = VerifiedInstaller::open(&path, bytes.len() as u64, &hash).unwrap();
    #[cfg(windows)]
    {
        assert!(
            std::fs::write(&path, b"modified").is_err(),
            "Verified executable must stay locked through elevation"
        );
        assert!(std::fs::remove_file(&path).is_err());
    }
    drop(verified);
    std::fs::write(&path, bytes.iter().map(|b| b ^ 1).collect::<Vec<_>>()).unwrap();
    assert!(VerifiedInstaller::open(&path, bytes.len() as u64, &hash).is_err());
    std::fs::write(&path, b"short").unwrap();
    assert!(VerifiedInstaller::open(&path, bytes.len() as u64, &hash).is_err());
}
async fn fixture_server(
    body: &'static [u8],
    declared: usize,
) -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let task = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        use tokio::io::AsyncReadExt;
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            request.push(socket.read_u8().await.unwrap());
        }
        socket
            .write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {declared}\r\nConnection: close\r\n\r\n"
                )
                .as_bytes(),
            )
            .await
            .unwrap();
        let _ = socket.write_all(body).await;
        let _ = socket.shutdown().await;
    });
    (format!("http://{address}/fixture.exe"), task)
}
#[tokio::test]
async fn downloader_promotes_only_verified_packages_and_cleans_partial_files() {
    let folder = Folder::new();
    let bytes = b"verified mock download";
    let hash = hex(&Sha256::digest(bytes));
    let target = folder.0.join("fixture.exe");
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let (url, server) = fixture_server(bytes, bytes.len()).await;
    let downloaded = timeout(
        Duration::from_secs(5),
        download(&client, &url, &target, bytes.len() as u64, &hash, |_| {}),
    )
    .await
    .unwrap()
    .unwrap();
    server.await.unwrap();
    assert_eq!(std::fs::read(downloaded.path()).unwrap(), bytes);
    drop(downloaded);
    std::fs::remove_file(&target).unwrap();
    for (body, declared, expected_hash) in [
        (&b"corrupted"[..], 9, hash.as_str()),
        (&b"short"[..], bytes.len(), hash.as_str()),
        (bytes.as_slice(), bytes.len(), "wrong-digest"),
    ] {
        let (url, server) = fixture_server(body, declared).await;
        assert!(download(
            &client,
            &url,
            &target,
            bytes.len() as u64,
            expected_hash,
            |_| {}
        )
        .await
        .is_err());
        server.await.unwrap();
        assert!(!target.exists());
        assert_eq!(
            std::fs::read_dir(&folder.0).unwrap().count(),
            0,
            "Failed downloads must not remain installable"
        );
    }
}
#[cfg(windows)]
#[test]
fn windows_probe_reads_real_host_without_changing_services() {
    let environment = inspect().unwrap();
    assert!(environment.boot_time_ms > 0);
    if let Some(path) = environment.installed_path {
        assert!(Path::new(&path).is_file());
    }
}
