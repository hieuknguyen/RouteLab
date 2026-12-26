use crate::{
    model::Proxy,
    proxy::upstream::{connect, invalid, read_address},
};
use std::{
    io,
    net::SocketAddr,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{watch, Semaphore},
    task::{JoinHandle, JoinSet},
};

#[derive(Default)]
struct Traffic {
    connected: AtomicU64,
    failed: AtomicU64,
}
struct Target {
    // None is explicit direct mode after the user deletes an active proxy.
    // A connection failure must never trigger this mode.
    proxy: Option<Proxy>,
    traffic: Traffic,
}
impl Target {
    fn new(proxy: Option<Proxy>) -> Arc<Self> {
        Arc::new(Self {
            proxy,
            traffic: Traffic::default(),
        })
    }
}
#[derive(serde::Serialize, Debug, PartialEq)]
pub struct RelayStats {
    pub connected: u64,
    pub failed: u64,
}
pub struct Relay {
    pub addr: SocketAddr,
    task: JoinHandle<()>,
    proxy: watch::Sender<Arc<Target>>,
}
impl Drop for Relay {
    fn drop(&mut self) {
        self.task.abort();
    }
}
impl Relay {
    pub async fn start(proxy: Proxy) -> Result<Self, String> {
        Self::bind(proxy, 0).await
    }
    pub async fn bind(proxy: Proxy, port: u16) -> Result<Self, String> {
        proxy.validate()?;
        proxy.require_secret()?;
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port))
            .await
            .map_err(|e| format!("Không mở được cổng 127.0.0.1:{port}: {e}"))?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;
        let (proxy, mut updates) = watch::channel(Target::new(Some(proxy)));
        let task = tokio::spawn(async move {
            let permits = Arc::new(Semaphore::new(128));
            let mut jobs = JoinSet::new();
            loop {
                tokio::select! {
                    biased;
                    changed=updates.changed()=>{
                        if changed.is_err() { break; }
                        // End tunnels to the previous upstream before accepting new ones.
                        jobs.abort_all();
                    }
                    _=jobs.join_next(),if !jobs.is_empty()=>{}
                    accepted=listener.accept()=>{
                        let Ok((socket,_))=accepted else{break};
                        let Ok(permit)=permits.clone().try_acquire_owned() else{continue};
                        let p=updates.borrow().clone();
                        jobs.spawn(async move{let _permit=permit;let _=handle(socket,p).await;});
                    }
                }
            }
        });
        Ok(Self { addr, task, proxy })
    }
    pub(crate) fn replace_proxy(&self, proxy: Proxy) {
        self.proxy.send_replace(Target::new(Some(proxy)));
    }
    pub(crate) fn use_direct(&self) {
        self.proxy.send_replace(Target::new(None));
    }
    pub fn stats(&self) -> RelayStats {
        let target = self.proxy.borrow();
        RelayStats {
            connected: target.traffic.connected.load(Ordering::Relaxed),
            failed: target.traffic.failed.load(Ordering::Relaxed),
        }
    }
    pub fn is_running(&self) -> bool {
        !self.task.is_finished()
    }
    pub async fn stop(&mut self) {
        self.task.abort();
        let _ = (&mut self.task).await;
    }
}
async fn negotiate(client: &mut TcpStream, p: Option<&Proxy>) -> io::Result<TcpStream> {
    let version = client.read_u8().await?;
    let n = client.read_u8().await? as usize;
    if version != 5 {
        return Err(invalid("SOCKS version"));
    }
    let mut methods = vec![0; n];
    client.read_exact(&mut methods).await?;
    if !methods.contains(&0) {
        client.write_all(&[5, 255]).await?;
        return Err(invalid("No supported local auth"));
    }
    client.write_all(&[5, 0]).await?;
    let mut h = [0; 4];
    client.read_exact(&mut h).await?;
    if h[0] != 5 || h[1] != 1 || h[2] != 0 {
        client.write_all(&[5, 7, 0, 1, 0, 0, 0, 0, 0, 0]).await?;
        return Err(invalid("Only CONNECT supported"));
    }
    let (host, port) = read_address(client, h[3]).await?;
    let connection = match p {
        Some(proxy) => connect(proxy, &host, port).await,
        None => {
            crate::proxy::upstream::address(&host, port)?;
            if port == 0 {
                return Err(invalid("Invalid port"));
            }
            TcpStream::connect((host.as_str(), port)).await
        }
    };
    let upstream = match connection {
        Ok(s) => s,
        Err(e) => {
            client.write_all(&[5, 1, 0, 1, 0, 0, 0, 0, 0, 0]).await?;
            return Err(e);
        }
    };
    client.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await?;
    Ok(upstream)
}
async fn handle(mut client: TcpStream, target: Arc<Target>) -> io::Result<()> {
    let result = tokio::time::timeout(
        Duration::from_secs(20),
        negotiate(&mut client, target.proxy.as_ref()),
    )
    .await
    .map_err(|_| invalid("Handshake timed out"))
    .and_then(|s| s);
    let mut upstream = result.inspect_err(|_| {
        target.traffic.failed.fetch_add(1, Ordering::Relaxed);
    })?;
    target.traffic.connected.fetch_add(1, Ordering::Relaxed);
    tokio::io::copy_bidirectional(&mut client, &mut upstream).await?;
    Ok(())
}
