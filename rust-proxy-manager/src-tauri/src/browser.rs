use crate::{
    model::{is_browser, Profile, Proxy},
    proxy::relay::Relay,
};
use std::{
    path::Path,
    process::{Child, Command},
};
pub struct Browser {
    pub child: Child,
    pub relay: Relay,
}
impl Browser {
    pub async fn start(profile: &Profile, proxy: Proxy, root: &Path) -> Result<Self, String> {
        let exe = Path::new(&profile.executable);
        if !exe.is_absolute() || !exe.is_file() || !is_browser(&profile.executable) {
            return Err("Đường dẫn trình duyệt không hợp lệ".into());
        }
        let dir = root.join("profiles").join(profile.id.to_string());
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let relay = Relay::start(proxy).await?;
        let child = Command::new(exe)
            .arg(format!("--user-data-dir={}", dir.display()))
            .arg(format!("--proxy-server=socks5://{}", relay.addr))
            .arg("--disable-quic")
            .arg("--force-webrtc-ip-handling-policy=disable_non_proxied_udp")
            .arg("--no-first-run")
            .arg("--no-default-browser-check")
            .arg("about:blank")
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(Self { child, relay })
    }
    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
    pub fn stop(&mut self) -> Result<(), String> {
        if self.alive() {
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                let s = Command::new("taskkill.exe")
                    .args(["/PID", &self.child.id().to_string(), "/T", "/F"])
                    .creation_flags(0x08000000)
                    .status()
                    .map_err(|e| e.to_string())?;
                if !s.success() && self.alive() {
                    return Err("Không dừng được trình duyệt".into());
                }
            }
            #[cfg(not(windows))]
            self.child.kill().map_err(|e| e.to_string())?;
            let _ = self.child.wait();
        }
        Ok(())
    }
}
