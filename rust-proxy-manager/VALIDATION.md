# Validation report — RouteLab 0.1.8

Windows x64 local checks passed with 40 Rust tests and 3 Node release tests, including the TypeScript and Vite production build.

- Reproduced the empty error in 0.1.7 by recovering a journal for a nonexistent firewall rule. In 0.1.8, the same Windows PowerShell query using a random test rule ID completes recovery and clears the test journal. No live firewall rule was created or removed by the test.
- A simulated lookup denial still stops recovery. A PowerShell process that exits with code 37 and no output now produces a diagnostic containing the code.
- The other computer was not accessed. Its exact Windows error and subsequent installation remain unverified.

## Previous 0.1.7 validation

Executed on Windows x64 on 2026-12-13:
- Reproduced the reported mismatch on the live 0.1.6 host without changing its configuration: configured upstream and live Edge relay both completed authenticated-TLS HTTPS requests to the public IP endpoint and reported the proxy exit; direct control reported the local ISP address.
- Existing browser retained established TCP connections created before routing was enabled and active UDP endpoints. A fresh isolated Edge TCP request and a fresh tab in the user's existing Edge profile both reported the proxy exit. The old WhatIsMyIP tab still displayed the original IPv4/IPv6 after reload. New TCP routing was verified, but the displayed old addresses alone do not establish the transport or whether that page obtained fresh results. An isolated fresh IPv6-only TCP check failed with connection reset instead of exposing the direct IPv6.
- Implemented browser TCP enforcement: temporary per-executable outbound UDP block; checks the active Windows Firewall profile instead of enabling it; reconnects only a same-session Chromium NetworkService utility worker with matching executable, parent executable and start time. Browser main/renderer are not selected. DNS/system traffic and non-browser/UDP rules retain their stated limitations.
- Added upstream IP preflight before route mutation; result explicitly labels the proxy-check IP and returns reconnect failure as a separate warning. It does not claim to have verified every application protocol.
- `build.ps1 -RunTests`: PASS, 37 Rust tests and 3 Node release tests. New firewall lifecycle tests use a mock runner, checking journal-before-setup, release, failed setup cleanup, recovery and rejected invalid executable paths. Final production rebuild after helper hardening/frontend copy changes passed.
- PowerShell syntax: PASS using AST parsing, with no firewall changes. Native selector read-only check found a current Edge NetworkService worker. Active Windows Firewall profile read-only check reported enabled and the script's enum comparison accepted it.
- Native reconnect script: PASS on an owned compiled fixture named msedge.exe with a main process, NetworkService worker and renderer. Reported one worker restarted; only that worker exited, while main and renderer remained alive. Original user Edge processes were not stopped. Fixture parent/renderer then exited through their owned cleanup path. This does not verify Edge's actual utility-process recovery.
- Signed NSIS build: PASS. Actual final EXE resource verified as requireAdministrator/uiAccess=false. Installer signature verified against embedded key; a modified installer was rejected. Local latest.json generated for v0.1.7. No GitHub publication.
- Final installer: 4,462,664 bytes; SHA-256 `D01E424FE08B369D365E6ABB01EAEF48F5179518B1B08AB65DB86E3D158C3BF8`.

Artifacts: `src-tauri/target/release/routelab.exe`, `src-tauri/target/release/bundle/nsis/RouteLab_0.1.7_x64-setup.exe`, matching `.sig` and `latest.json`.

The initial build validation did not exercise the elevated production runtime; the live follow-up below supersedes that limitation for this host. Still not executed: full IPv4/IPv6/QUIC packet capture, GPO/local-rule restrictions, clean-machine installation, and public updater delivery. Script/source retrieval from the public WhatIsMyIP asset URL was blocked by Cloudflare; no bypass was attempted.

### Live follow-up on 2026-12-13

- Installed and launched production 0.1.7 with the user's UAC acceptance. Confirmed a real ProxiFyre child, the per-Edge UDP firewall rule, and an actual Edge NetworkService worker created after the earlier apply operation. The engine's process status alone is not evidence of a changed public IP.
- During a later diagnostic interval, RouteLab and ProxiFyre were both absent. Direct-IP results collected in that interval do not demonstrate a routing failure with the engine running. A bounded Edge-only proxy-policy probe restored the original absence of its registry value and exited; no temporary browser policy was left behind. That probe did not establish a successful live policy change.
- Reopened RouteLab and, after the user started the engine, confirmed a new ProxiFyre child and its active Edge relay. A fresh HTTPS request from the user's existing Edge profile, with a unique query to avoid an earlier cached result, returned the configured proxy exit IPv4. Edge was kept open throughout.
- The old WhatIsMyIP tab still displayed the original addresses after reload. A fresh query on that same site visibly failed with `ERR_QUIC_PROTOCOL_ERROR`; therefore its displayed old addresses were not accepted as a current IP check. That site's fresh-load failure remains unresolved. No claim is made that all browser protocols or IPv6 have been verified.

## Previous 0.1.6 validation

Executed on Windows x64 on 2026-12-13:
- Final `H:\RouteLab\build.ps1 -RunTests`: PASS. TypeScript/Vite build, 34 Rust tests, 3 Node manifest tests, signed NSIS package and EXE Administrator-manifest verification. Formatting check passed. Root/project GitHub workflow YAML parses and copies match.
- Administrator manifest: PASS. Windows SDK `mt.exe` extracted RT_MANIFEST #1 from the actual final production EXE; `requestedExecutionLevel=requireAdministrator` and `uiAccess=false` confirmed. Test builds explicitly exclude the default `admin-manifest` feature; final Tauri production builds include it. The production binary was not launched, so no unattended UAC or automatic engine installation was triggered.
- Configuration lease tests: PASS. Existing config backed up and restored byte-for-byte; concurrent edits preserved; crash recovery before/after backup move; rejection of invalid backup paths and changed backups; Windows lock excludes a second session; generated config removed when there was no original. Only temporary fixture files were used.
- Engine lifetime: PASS. Closing a Windows Job Object stopped only a harmless owned test child within five seconds rather than allowing its 60-second command to continue. No real ProxiFyre process or service was stopped during validation.
- Runtime queue/gates: PASS. Busy profiles/proxies/maintenance are not considered idle; installation reservation and errors release correctly; active bot relay survives rejected preparation. Automatic startup now waits for idle and retries transient failures with capped backoff.
- Updater signature: PASS against embedded key; a modified final installer rejected. Generated local v0.1.6 `latest.json`. No GitHub code or release was published.
- Final product version: `0.1.6`; installer size: `4,434,893` bytes.
- SHA-256: `E2A6A59004DC278B8415A3107CE79555C4AE7245B44F3F62C0BB4032D4D1D543`.

Artifacts:
- `src-tauri/target/release/routelab.exe`
- `src-tauri/target/release/bundle/nsis/RouteLab_0.1.6_x64-setup.exe`
- Corresponding `.exe.sig` and `latest.json` in the same NSIS folder.

Not executed: actual UAC acceptance, automatic first-launch installation on a clean VM, actual ProxiFyre service/console handover/restoration, driver reboot continuation, Internet/IP routing and public updater delivery. Windows Job Object/config-journal behavior was verified separately with harmless owned children and fixture files; this does not establish end-to-end driver operation. Native production UI was intentionally not launched because it now requires elevation and starts engine preparation automatically. Configuration is restored after a subsequent open/apply following a crash, but a previously stopped external service is not restarted immediately when RouteLab is forcibly killed; custom console CLI arguments are not preserved. See ENGINE_SETUP.md.

## Previous 0.1.5 validation

Executed on Windows x64 on 2026-12-13:
- `H:\RouteLab\build.ps1 -RunTests`: PASS. TypeScript/Vite production build, 28 Rust tests, 3 Node manifest tests, signed Tauri NSIS build. Rust formatting check passed.
- Engine setup tests: PASS. Loopback downloads accept only the expected size and SHA-256, reject corruption/truncation and remove partial files. The Windows verifier keeps a handle that prevents writing/deleting a verified package. Known SHA-256 vector, installer cancellation/failure/reboot exit codes, boot-session comparison and service command-path comparison passed.
- Runtime tests: PASS. Engine installation reserves the idle runtime, blocks app installation/other setup, releases reservation on failure including configuration-save failure, and saves the engine path only on the completed-success path. Rejecting setup while a bot relay is running leaves that relay usable.
- Native Windows probe: PASS, read-only architecture/.NET/SCM/driver/payload checks. No prerequisite installer, driver install, UAC or routing operation was invoked by tests.
- Production smoke check: launched only an owned v0.1.5 process; verified bundled UI, version and navigation entries. Window remained responding. Desktop input did not switch pages despite reported successful clicks/activation/keyboard input, so the setup panel and installation button were not exercised through native UI. Stopped only the owned smoke process; left the user's existing RouteLab instance running and changed no saved configuration.
- Updater signature: PASS against the embedded public key; modified installer rejected. Generated local v0.1.5 `latest.json`. No GitHub release was published.
- SHA-256 of final installer: `7BDDDFCFF78BFF08C05970FC1F7D9346B84350472A936B46B9B526E4DA1CC8B6`.

Artifacts:
- `src-tauri/target/release/routelab.exe`
- `src-tauri/target/release/bundle/nsis/RouteLab_0.1.5_x64-setup.exe`
- Corresponding `.exe.sig` and `latest.json` in the same NSIS folder.

Not executed: downloading/executing the real ProxiFyre bootstrapper, UAC acceptance/cancellation, actual driver/Visual C++ installation, reboot continuation, installer repair/adoption on a real existing install, real per-application IP switching, and public updater delivery. Automatic approval review rejected the development-time command downloading the official setup executable, reporting only `blocked by policy`. Validation continued using harmless local mock payloads; no claim is made that end-to-end installation succeeded. The pinned ProxiFyre v2.10.0 asset name, size and SHA-256 were read from the official release API, and installer behavior was checked against version-tagged upstream source/documentation. See ENGINE_SETUP.md.

## Previous 0.1.4 validation

Executed on Windows x64 on 2026-12-13:
- `H:\RouteLab\build.ps1 -RunTests`: PASS. TypeScript/Vite production build, 21 Rust tests, 3 Node manifest tests, signed Tauri NSIS build. Rust formatting check passed.
- Native process tests: PASS. Queried real Windows process identity and window enumeration; valid PID/start time/path accepted, stale or altered identity and exited process rejected. Only harmless owned test children were started/stopped.
- Application routing tests: PASS. Same EXE upserts preserve rule ID across path case/separator differences; missing authentication and protected EXEs rejected; browser TCP rules use stable loopback endpoints and omit upstream credentials from engine config.
- Live switching test: PASS with local mock upstream proxies and a harmless owned child standing in for the engine. Changing one rule closes its old tunnel, preserves its listening port and engine child PID, and leaves a second rule's existing tunnel working. No packet-filter driver is invoked by this test.
- Browser/bot conflict test: PASS. Rejected browser rule leaves the active local bot relay working and saved config unchanged.
- Native production UI smoke check: PASS. Loaded bundled `http://tauri.localhost/` UI at v0.1.4, opened **Ứng dụng đang mở**, enumerated real windows, filtered by EXE, selected a running application and confirmed the EXE details and proxy selector. Apply correctly stayed disabled without Administrator privileges or an engine path. No saved configuration was changed and no routing was enabled; the owned smoke-test app was stopped afterward.
- Signature verification: PASS against the embedded updater public key; a modified installer was rejected. Generated `latest.json` for v0.1.4 locally. No GitHub release was published.
- SHA-256 of final installer: `7B957AC22E4A904DCAE3433D8005F6A848565AB2294060F1F10EAE6FB17CF202`.

Artifacts:
- `src-tauri/target/release/routelab.exe`
- `src-tauri/target/release/bundle/nsis/RouteLab_0.1.4_x64-setup.exe`
- Corresponding `.exe.sig` and `latest.json` in the same NSIS folder.

Not executed: real per-application IP switching, engine restart/rollback with the actual driver, UDP/QUIC/DNS capture, installing the bundle, and downloading/installing a public updater release. This host has no configured ProxiFyre path or installed `ndisrd` driver. Rules apply to the executable family, not an isolated PID/window/profile; picker rules route TCP only. Existing direct connections need reconnection in the target app.

## Previous 0.1.3 validation

Executed on Windows x64 on 2026-12-10:
- Signed NSIS build: PASS. Installer and signature generated with the local updater signing key; embedded public key and HTTPS GitHub Releases endpoint configured. Signed-version binding is required.
- `H:\RouteLab\build.ps1 -RunTests`: PASS, 14 Rust tests plus 3 Node release tests. New tests prove an active SOCKS5 bot port survives a rejected update, only one installer reserves the idle runtime, and cancellation releases the runtime lock.
- Signature verification: PASS using `examples/verify_update.rs` against the final installer and the public key embedded in `tauri.conf.json`. Changing one byte in the installer was correctly rejected.
- Production binary smoke check: `http://tauri.localhost/` loaded the bundled UI; updater showed version 0.1.3 and the expected nonfatal missing-release/latest.json status. Startup checking reached the actual GitHub endpoint. Manual button interaction was not verified because the desktop tool could not obtain input geometry.
- Fixed build ordering and added the standard custom-protocol feature: tests no longer leave a development-server-dependent EXE as the delivered standalone application. Tests run before the final Tauri build.
- `latest.json` generated for the Windows x64 signed installer; GitHub workflow YAML parses successfully. Root and standalone-project workflow copies match.
- SHA-256 of the final installer: `410FF4FCBB5422D08CAB50A69C0FD2DD05C260E0407FAF6AA2555218E8392C59`.

Artifacts:
- `src-tauri/target/release/routelab.exe`
- `src-tauri/target/release/bundle/nsis/RouteLab_0.1.3_x64-setup.exe`
- Corresponding `.exe.sig` and `latest.json` in the same NSIS folder.

Not yet executed: publishing source/releases, configuring GitHub signing secrets, running the GitHub workflow, downloading a newer public release and installing/restarting through the updater. Versions 0.1.2 and older need the bootstrap installer once.

## Previous 0.1.2 validation

Executed on Windows x64 on 2026-12-10:
- `H:\RouteLab\build.ps1 -RunTests`: PASS. TypeScript/Vite production build, Tauri release build with the tray-icon feature, NSIS packaging, and 12/12 Rust integration tests succeeded.
- `cargo fmt`: PASS.
- Native UI smoke check: launched the newly built app, verified the Chạy nền button and version text, activated the button through accessibility, then confirmed the main window was hidden and the RouteLab process was still responding. No saved proxy configuration was changed.
- The window automation tool could not target the hidden window or the system tray. The title-bar close action, tray restore/quit actions, and real proxy continuity while hidden have not been exercised end to end.
- Artifact: `src-tauri/target/release/bundle/nsis/RouteLab_0.1.2_x64-setup.exe` (3.75 MiB); embedded product version 0.1.2.

## Previous 0.1.1 validation

Executed on Windows x64 on 2026-12-09:
- Node.js 24.22.0, npm 11.19.1, Rust 1.100.1 MSVC, Visual Studio Build Tools 2022.
- `H:\RouteLab\build.ps1 -RunTests`: PASS, including npm dependency installation, TypeScript check, Vite production build, Tauri release build, NSIS packaging, and Rust tests with the locked dependency graph.
- Rust integration tests: 12 passed, 0 failed. Six existing protocol tests and six local-proxy tests cover occupied/fixed ports, stop/restart and tunnel cleanup, live upstream switching, two-bot isolation, authenticated HTTP CONNECT, rejected active-port edits, old-config compatibility, password omission, and loop prevention.
- `cargo fmt`: PASS.
- Native UI smoke check: launched the newly built app, viewed the Proxy cho bot screen and creation form, then closed the test window without saving configuration. The installed older instance was left running.

Artifacts:
- `src-tauri/target/release/routelab.exe`
- `src-tauri/target/release/bundle/nsis/RouteLab_0.1.1_x64-setup.exe`

Not executed: installing the new bundle, real Internet proxy/IP checks, connecting the user's Playwright bot, driver routing, DNS/UDP/IPv6 leak tests, and end-to-end persistence through the UI. Local proxy integration tests use loopback mock upstream servers.

## Historical report from the original 0.1.0 source archive

Executed in Linux x64 on 2026-12-09:
- Node.js 24.22.3; npm 11.21.3; dependencies resolved into package-lock.json.
- npm run build: PASS (TypeScript typecheck + Vite production assets).
- Rust stable 1.100.1, cargo test --locked --manifest-path src-tauri/Cargo.toml --no-default-features: PASS, 6 integration tests.
- cargo fmt --manifest-path src-tauri/Cargo.toml: PASS.
- Tauri CLI recognized the app configuration (tauri info).

Not executed: Tauri desktop build, Windows-specific engine/launcher branches, real proxy IP checks, Windows Packet Filter/ProxiFyre, NSIS installer, DNS/UDP/IPv6 leak testing.
The Linux host lacks Linux WebKitGTK and is not a Windows VM. No Windows executable is included. Follow README and TESTING.md on your own Windows test machine. The Windows GitHub Actions workflow is included but not run.
