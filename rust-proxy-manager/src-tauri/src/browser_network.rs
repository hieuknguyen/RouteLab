//! Force Chromium to reconnect through a new TCP rule instead of reusing an
//! older direct socket or QUIC session. Never closes the browser or its tabs.
use crate::model::{is_browser, Config};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};
use uuid::Uuid;

const JOURNAL: &str = "routelab-browser-network.json";
#[derive(Clone, Serialize, Deserialize)]
struct BrowserRule {
    id: Uuid,
    executable: String,
}
impl BrowserRule {
    fn validate(&self) -> Result<(), String> {
        if !Path::new(&self.executable).is_absolute() || !is_browser(&self.executable) {
            return Err("Quy tắc bảo vệ mạng trình duyệt không hợp lệ".into());
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Add,
    Remove,
}
fn rules(config: &Config) -> Vec<BrowserRule> {
    config
        .rules
        .iter()
        .filter(|r| r.enabled && !r.udp && is_browser(&r.executable))
        .map(|r| BrowserRule {
            id: r.id,
            executable: r.executable.clone(),
        })
        .collect()
}
fn read(root: &Path) -> Result<Vec<BrowserRule>, String> {
    let path = root.join(JOURNAL);
    match fs::metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
        Ok(meta) if !meta.is_file() || meta.len() > 65536 => {
            return Err("Nhật ký mạng trình duyệt không hợp lệ".into())
        }
        _ => {}
    }
    let rows: Vec<BrowserRule> =
        serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    for row in &rows {
        row.validate()?;
    }
    Ok(rows)
}
type Runner = fn(Action, &[BrowserRule]) -> Result<(), String>;
pub struct BrowserNetwork {
    root: PathBuf,
    runner: Runner,
    released: bool,
}
impl BrowserNetwork {
    /// Caller holds ConfigLease's directory lock during recovery/acquisition.
    pub fn recover(root: &Path) -> Result<(), String> {
        Self::recover_with(root, native_rules)
    }
    fn recover_with(root: &Path, runner: Runner) -> Result<(), String> {
        let rows = read(root)?;
        if rows.is_empty() {
            if root.join(JOURNAL).is_file() {
                fs::remove_file(root.join(JOURNAL)).map_err(|e| e.to_string())?;
            }
            return Ok(());
        }
        runner(Action::Remove, &rows)?;
        fs::remove_file(root.join(JOURNAL)).map_err(|e| e.to_string())
    }
    pub fn acquire(root: &Path, config: &Config) -> Result<Self, String> {
        Self::acquire_with(root, config, native_rules)
    }
    fn acquire_with(root: &Path, config: &Config, runner: Runner) -> Result<Self, String> {
        Self::recover_with(root, runner)?;
        let rows = rules(config);
        for row in &rows {
            row.validate()?;
        }
        let mut lease = Self {
            root: root.into(),
            runner,
            released: rows.is_empty(),
        };
        if rows.is_empty() {
            return Ok(lease);
        }
        // Persist exact owned IDs before creating rules, so a partial install or
        // crash can be cleaned without touching unrelated firewall rules.
        use std::io::Write;
        let bytes = serde_json::to_vec(&rows).map_err(|e| e.to_string())?;
        let temporary = root.join(format!("routelab-browser-{}.tmp", Uuid::new_v4()));
        let written = (|| {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)
                .map_err(|e| e.to_string())?;
            file.write_all(&bytes)
                .and_then(|_| file.sync_all())
                .map_err(|e| e.to_string())?;
            drop(file);
            fs::rename(&temporary, root.join(JOURNAL)).map_err(|e| e.to_string())
        })();
        if let Err(error) = written {
            let _ = fs::remove_file(temporary);
            lease.released = true;
            return Err(error);
        }
        if let Err(error) = runner(Action::Add, &rows) {
            return Err(match lease.release() {
                Ok(()) => error,
                Err(cleanup) => format!("{error}. Chưa dọn được quy tắc tạm: {cleanup}"),
            });
        }
        Ok(lease)
    }
    pub fn release(&mut self) -> Result<(), String> {
        if !self.released {
            Self::recover_with(&self.root, self.runner)?;
            self.released = true;
        }
        Ok(())
    }
}
impl Drop for BrowserNetwork {
    fn drop(&mut self) {
        let _ = self.release();
    }
}

const FIREWALL_SCRIPT: &str = r#"
$ErrorActionPreference='Stop'
$rows = @($env:ROUTELAB_NETWORK_RULES | ConvertFrom-Json)
if ($env:ROUTELAB_NETWORK_ACTION -eq 'add') {
  $categories=@(Get-NetConnectionProfile -ErrorAction Stop | Select-Object -ExpandProperty NetworkCategory -Unique)
  if($categories.Count -eq 0) { throw 'Cannot determine the active Windows network profile.' }
  foreach($category in $categories) {
    $profile=if("$category" -eq 'DomainAuthenticated') {'Domain'} else {"$category"}
    if((Get-NetFirewallProfile -Name $profile -PolicyStore ActiveStore -ErrorAction Stop).Enabled -ne 'True') { throw 'Windows Firewall is disabled for an active network profile; QUIC protection cannot be enforced.' }
  }
}
foreach ($row in $rows) {
  $name='RouteLab-Browser-TCP-'+$row.id
  try {
    $existing=Get-NetFirewallRule -Name $name -PolicyStore PersistentStore -ErrorAction Stop
  } catch {
    # Only an absent rule is safe to ignore. Keep the recovery journal on lookup errors.
    if ($_.FullyQualifiedErrorId -ne 'CmdletizationQuery_NotFound_InstanceID,Get-NetFirewallRule') { throw }
    $existing=$null
  }
  if ($existing) {
    $programs=@($existing | Get-NetFirewallApplicationFilter | Select-Object -ExpandProperty Program)
    if ($existing.Group -ne 'RouteLab Browser TCP' -or $programs.Count -ne 1 -or $programs[0] -ine $row.executable) { throw 'A conflicting firewall rule has a different owner or program.' }
    $existing | Remove-NetFirewallRule -ErrorAction Stop
  }
  if ($env:ROUTELAB_NETWORK_ACTION -eq 'add') {
    New-NetFirewallRule -Name $name -DisplayName $name -Group 'RouteLab Browser TCP' -Description 'Temporary UDP block while RouteLab routes this browser through TCP. Removed when routing stops.' -Direction Outbound -Action Block -Program $row.executable -Protocol UDP -Profile Any -Enabled True -PolicyStore PersistentStore -ErrorAction Stop | Out-Null
  }
}
# A handled missing rule must not determine the exit status of powershell -Command.
exit 0
"#;
// Only count listeners owned by the new ProxiFyre process. RouteLab's own
// upstream relays already listen before the packet router is even spawned.
#[cfg(windows)]
const WAIT_LISTENERS: &str = r#"
$ErrorActionPreference='Stop'
$owner=[int]$env:ROUTELAB_ENGINE_PID
$required=[int]$env:ROUTELAB_TCP_RULES
$timer=[Diagnostics.Stopwatch]::StartNew()
do {
  if (-not (Get-Process -Id $owner -ErrorAction SilentlyContinue)) { throw 'ProxiFyre exited before opening TCP listeners.' }
  # Count one IPv4 listener per TCP relay. An IPv6 listener for the same
  # relay must not satisfy the check for a second application.
  $ports=@(Get-NetTCPConnection -State Listen -OwningProcess $owner -ErrorAction SilentlyContinue | Where-Object { $_.LocalAddress -notlike '*:*' })
  if ($ports.Count -ge $required) { exit 0 }
  Start-Sleep -Milliseconds 250
} while ($timer.Elapsed.TotalSeconds -lt 15)
throw 'ProxiFyre TCP listeners did not become ready in time.'
"#;

pub async fn wait_for_listeners(pid: u32, count: usize) -> Result<(), String> {
    #[cfg(windows)]
    {
        tokio::task::spawn_blocking(move || {
            powershell(
                WAIT_LISTENERS,
                &[
                    ("ROUTELAB_ENGINE_PID", pid.to_string()),
                    ("ROUTELAB_TCP_RULES", count.to_string()),
                ],
            )
            .map(|_| ())
            .map_err(|e| format!("Chưa xác nhận được cổng TCP của ProxiFyre. {e}"))
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[cfg(not(windows))]
    {
        let _ = (pid, count);
        Err("Chỉ hỗ trợ Windows".into())
    }
}
const RECONNECT_SCRIPT: &str = r#"
$ErrorActionPreference='Stop'
$count=0
$target=$env:ROUTELAB_BROWSER_EXE
$session=(Get-Process -Id $PID).SessionId
$workers=@(Get-CimInstance Win32_Process -Filter "Name='msedge.exe' OR Name='chrome.exe' OR Name='brave.exe'" | Where-Object {
  $_.SessionId -eq $session -and $_.ExecutablePath -ieq $target -and $_.CommandLine -match '(^|\s)--type=utility(\s|$)' -and $_.CommandLine -match '(^|\s)--utility-sub-type=network\.mojom\.NetworkService(\s|$)'
})
foreach($worker in $workers) {
  $parent=Get-CimInstance Win32_Process -Filter ("ProcessId="+$worker.ParentProcessId) -ErrorAction SilentlyContinue
  if(-not $parent -or $parent.ExecutablePath -ine $target) { continue }
  $process=Get-Process -Id $worker.ProcessId -ErrorAction SilentlyContinue
  if(-not $process) { continue }
  # StartTime opens/caches the process handle; reject a reused PID and never
  # select the browser's main process, renderer, GPU or unrelated utility.
  $start=$process.StartTime.ToUniversalTime()
  if([Math]::Abs(($start-$worker.CreationDate.ToUniversalTime()).TotalSeconds) -gt 1) { continue }
  if($process.MainModule.FileName -ine $target) { continue }
  Stop-Process -InputObject $process -Force -ErrorAction Stop
  $count++
}
@{ restarted_network_workers=$count } | ConvertTo-Json -Compress
"#;
#[cfg(windows)]
fn powershell(script: &str, environment: &[(&str, String)]) -> Result<String, String> {
    use std::{
        os::windows::{ffi::OsStringExt, process::CommandExt},
        process::{Command, Stdio},
        time::{Duration, Instant},
    };
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
    let mut buffer = [0u16; 32768];
    let size = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    if size == 0 || size >= buffer.len() {
        return Err("Không tìm thấy System32".into());
    }
    let powershell_root = PathBuf::from(std::ffi::OsString::from_wide(&buffer[..size]))
        .join("WindowsPowerShell/v1.0");
    let executable = powershell_root.join("powershell.exe");
    let mut command = Command::new(executable);
    command
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(0x08000000);
    // Elevated helpers load only the Windows inbox modules, not modules from
    // a user-writable Documents directory or the inherited PSModulePath.
    command.env("PSModulePath", powershell_root.join("Modules"));
    for (name, value) in environment {
        command.env(name, value);
    }
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Windows chưa hoàn tất chuyển mạng trình duyệt sau 60 giây".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let result = child.wait_with_output().map_err(|e| e.to_string())?;
    if !result.status.success() {
        let detail = [&result.stderr, &result.stdout]
            .into_iter()
            .map(|bytes| String::from_utf8_lossy(bytes))
            .find(|text| !text.trim().is_empty())
            .map(|text| text.trim().chars().take(1800).collect::<String>())
            .unwrap_or_else(|| "Windows không trả về chi tiết lỗi.".into());
        let code = result.status.code().map_or_else(
            || result.status.to_string(),
            |code| format!("mã thoát {code}"),
        );
        return Err(format!("PowerShell gặp lỗi ({code}). {detail}"));
    }
    Ok(String::from_utf8_lossy(&result.stdout).into_owned())
}
fn native_rules(action: Action, rows: &[BrowserRule]) -> Result<(), String> {
    if rows.is_empty() {
        return Ok(());
    }
    #[cfg(windows)]
    {
        powershell(
            FIREWALL_SCRIPT,
            &[
                (
                    "ROUTELAB_NETWORK_RULES",
                    serde_json::to_string(rows).map_err(|e| e.to_string())?,
                ),
                (
                    "ROUTELAB_NETWORK_ACTION",
                    if action == Action::Add {
                        "add"
                    } else {
                        "remove"
                    }
                    .into(),
                ),
            ],
        )
        .map_err(|error| {
            let operation = match action {
                Action::Add => "thiết lập",
                Action::Remove => "dọn",
            };
            format!("Không thể {operation} quy tắc Windows Firewall cho trình duyệt. {error}")
        })?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = action;
        Err("Chuyển mạng trình duyệt chỉ hỗ trợ Windows".into())
    }
}
pub async fn reconnect(executable: &str) -> Result<u32, String> {
    if !is_browser(executable) {
        return Ok(0);
    }
    let executable = executable.to_owned();
    #[cfg(windows)]
    {
        tokio::task::spawn_blocking(move || {
            let output = powershell(RECONNECT_SCRIPT, &[("ROUTELAB_BROWSER_EXE", executable)])
                .map_err(|error| format!("Không thể làm mới kết nối trình duyệt. {error}"))?;
            let result: serde_json::Value =
                serde_json::from_str(output.trim()).map_err(|e| e.to_string())?;
            Ok(result["restarted_network_workers"]
                .as_u64()
                .ok_or("Không nhận được kết quả làm mới mạng")? as u32)
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[cfg(not(windows))]
    {
        let _ = executable;
        Err("Chỉ hỗ trợ Windows".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Protocol, Proxy, Rule};
    fn ok(_: Action, _: &[BrowserRule]) -> Result<(), String> {
        Ok(())
    }
    fn fail_add(action: Action, _: &[BrowserRule]) -> Result<(), String> {
        if action == Action::Add {
            Err("mock firewall failure".into())
        } else {
            Ok(())
        }
    }
    fn fixture() -> (PathBuf, Config) {
        let root = std::env::temp_dir().join(format!("routelab-browser-test-{}", Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        let p = Proxy {
            id: Uuid::new_v4(),
            name: "mock".into(),
            protocol: Protocol::Socks5,
            host: "127.0.0.1".into(),
            port: 1080,
            username: "".into(),
            password: "".into(),
        };
        let rule = Rule {
            id: Uuid::new_v4(),
            executable: root.join("msedge.exe").to_string_lossy().into_owned(),
            proxy_id: p.id,
            enabled: true,
            udp: false,
        };
        (
            root,
            Config {
                proxies: vec![p],
                rules: vec![rule],
                ..Default::default()
            },
        )
    }
    #[test]
    #[cfg(windows)]
    fn readiness_waits_for_tcp_and_ignores_duplicate_ipv6_listener() {
        let script = format!(
            r#"
            $script:polls = 0
            function Get-NetTCPConnection {{
                $script:polls++
                if ($script:polls -eq 1) {{ return }}
                @{{LocalAddress='0.0.0.0'}}
                @{{LocalAddress='::'}}
                if ($script:polls -eq 3) {{
                    [Console]::WriteLine('second listener')
                    @{{LocalAddress='0.0.0.0'}}
                }}
                if ($script:polls -gt 3) {{ throw 'missed second listener' }}
            }}
            {WAIT_LISTENERS}
        "#
        );
        let result = powershell(
            &script,
            &[
                ("ROUTELAB_ENGINE_PID", std::process::id().to_string()),
                ("ROUTELAB_TCP_RULES", "2".into()),
            ],
        )
        .unwrap();
        assert_eq!(result.trim(), "second listener");
    }
    #[tokio::test]
    #[cfg(windows)]
    async fn readiness_detects_a_real_owned_listener() {
        let _listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        wait_for_listeners(std::process::id(), 1).await.unwrap();
    }
    #[test]
    #[cfg(windows)]
    fn startup_recovers_when_windows_already_removed_the_rule() {
        let (root, config) = fixture();
        // Only a journal fixture, with a fresh UUID and a nonexistent test EXE.
        fs::write(
            root.join(JOURNAL),
            serde_json::to_vec(&rules(&config)).unwrap(),
        )
        .unwrap();
        BrowserNetwork::recover(&root).unwrap();
        assert!(!root.join(JOURNAL).exists());
        fs::remove_dir(root).unwrap();
    }
    #[test]
    #[cfg(windows)]
    fn firewall_lookup_errors_are_not_treated_as_missing_rules() {
        let script =
            format!("function Get-NetFirewallRule {{ throw 'lookup denied' }}\n{FIREWALL_SCRIPT}");
        let error = powershell(
            &script,
            &[
                ("ROUTELAB_NETWORK_ACTION", "remove".into()),
                ("ROUTELAB_NETWORK_RULES", r#"[{"id":"test"}]"#.into()),
            ],
        )
        .unwrap_err();
        assert!(error.contains("lookup denied"), "{error}");
    }
    #[test]
    #[cfg(windows)]
    fn silent_powershell_failure_still_reports_the_exit_code() {
        let error = powershell("exit 37", &[]).unwrap_err();
        assert!(error.contains("37"), "{error}");
    }
    #[test]
    fn browser_rules_are_recorded_before_setup_and_removed_on_release() {
        let (root, config) = fixture();
        let mut lease = BrowserNetwork::acquire_with(&root, &config, ok).unwrap();
        assert_eq!(read(&root).unwrap().len(), 1);
        assert_eq!(read(&root).unwrap()[0].id, config.rules[0].id);
        lease.release().unwrap();
        assert!(!root.join(JOURNAL).exists());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn failed_setup_cleans_its_journal_and_non_browser_or_udp_rules_are_ignored() {
        let (root, mut config) = fixture();
        assert!(BrowserNetwork::acquire_with(&root, &config, fail_add).is_err());
        assert!(!root.join(JOURNAL).exists());
        config.rules[0].udp = true;
        assert!(rules(&config).is_empty());
        config.rules[0].udp = false;
        config.rules[0].executable = root.join("other.exe").to_string_lossy().into_owned();
        assert!(rules(&config).is_empty());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn abandoned_rules_are_recovered_and_invalid_record_paths_are_rejected() {
        let (root, config) = fixture();
        let mut lease = BrowserNetwork::acquire_with(&root, &config, ok).unwrap();
        lease.released = true;
        drop(lease);
        BrowserNetwork::recover_with(&root, ok).unwrap();
        assert!(!root.join(JOURNAL).exists());
        fs::write(
            root.join(JOURNAL),
            format!(
                r#"[{{"id":"{}","executable":"other.exe"}}]"#,
                Uuid::new_v4()
            ),
        )
        .unwrap();
        assert!(BrowserNetwork::recover_with(&root, ok).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
