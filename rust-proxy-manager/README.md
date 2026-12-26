# RouteLab — Rust Proxy Manager
**Windows 10/11 x64 · Tauri 2 + React + TypeScript · MVP v0.1.10**

Ứng dụng desktop kết hợp Browser Profile Manager (Chrome/Edge/Brave) và quy tắc định tuyến theo ứng dụng Windows. Không thay đổi cài đặt proxy hệ thống. Đây là source MVP, chưa phải bản binary đã được kiểm định, không cam kết ẩn danh, kill switch hoặc IP leak protection tuyệt đối.

## Chức năng

| Tính năng | Cách thực hiện |
|---|---|
| Thêm/sửa/xóa proxy | Rust + SQLite, SOCKS5 / HTTP CONNECT (proxy TCP không TLS), xác thực username/password |
| Test IP | Rust SOCKS5 relay + reqwest qua api.ipify.org, thời gian toàn bộ HTTP request (không phải ping) |
| Profile trình duyệt | Thư mục user-data-dir theo UUID, SOCKS5 loopback port ngẫu nhiên riêng, khởi chạy/dừng và PID |
| Proxy cho bot/profile có sẵn | Cổng SOCKS5 loopback cố định, đổi proxy đầu ra trong RouteLab; bot vẫn tự mở Chrome với profile cũ |
| Chạy nền | Bấm X hoặc Chạy nền để ẩn cửa sổ, giữ proxy hoạt động; mở lại/thoát hẳn từ khay hệ thống |
| Cập nhật qua GitHub | Tự kiểm tra/tải bản mới đã ký; cài và mở lại trong app khi các proxy đã dừng |
| Ứng dụng đang mở | Chọn cửa sổ theo tên/PID/đường dẫn, xác minh tiến trình rồi áp dụng hoặc đổi proxy TCP khi engine đang chạy |
| Quy tắc EXE | Tạo/sửa/xóa, bật/tắt, SOCKS5 TCP/UDP hoặc HTTP CONNECT TCP qua local relay |
| Engine Windows | Adapter Rust tạo app-config.json, khởi chạy/dừng ProxiFyre portable đã được cài đặt riêng |
| Cài engine tự động | Tải bộ cài ProxiFyre được ghim SHA-256, cài driver/Visual C++ qua UAC, kiểm tra kết quả và tự lưu đường dẫn |
| Dữ liệu | SQLite, password chỉ sống trong RAM của RouteLab; không lưu trong SQLite |
| Giao diện | 6 trang, trạng thái tiến trình thật, lỗi backend, không có dữ liệu demo giả |

## Kiến trúc

```mermaid
flowchart TD
 UI[React UI] --> IPC[Tauri commands]
 IPC --> DB[SQLite config]
 IPC --> Browser[Browser manager]
 Browser --> Relay[SOCKS5 local relay per profile]
 Relay --> Upstream[SOCKS5 or HTTP CONNECT]
 IPC --> Adapter[Routing adapter]
 Adapter --> Engine[ProxiFyre + Windows Packet Filter]
 Engine --> SOCKS[SOCKS5 upstream]
 Engine --> Relay
```

Chrome profile A → cổng loopback A → proxy A. Profile B → cổng loopback B → proxy B.
Quy tắc ứng dụng khác → engine Windows Packet Filter → SOCKS5 tương ứng hoặc Rust relay → HTTP CONNECT.

Phần proxy relay, quản lý process, database, IPC và adapter viết Rust. Packet interception dùng engine bên ngoài, **không** phải driver WFP/WinDivert tự viết. Engine này được lựa chọn để tránh tự triển khai kernel driver chưa kiểm định.

## 1. Cài đặt công cụ build

Trên Windows 10/11 x64:
- Rust stable MSVC: https://rustup.rs/ (toolchain `stable-x86_64-pc-windows-msvc`).
- Visual Studio Build Tools, workload **Desktop development with C++**, gồm MSVC và Windows SDK.
- Microsoft Edge WebView2 Runtime.
- Node.js 22 LTS trở lên, npm.
- Google Chrome / Microsoft Edge / Brave đã cài nếu cần browser profile.

Tài liệu Tauri: https://v2.tauri.app/start/prerequisites/

Giải nén archive, mở PowerShell ở thư mục chứa package.json:

```powershell
rustup default stable-x86_64-pc-windows-msvc
rustc --version
cargo --version
node -v
npm -v
npm ci
npm run tauri dev
```

Bản desktop mặc định yêu cầu quyền Administrator bằng manifest. Chấp nhận UAC của Windows khi mở app; không cần chọn Run as administrator thủ công. Bản build dành cho test tắt feature admin-manifest để kiểm thử không tạo UAC.

## 2. Build installer và chạy test

```powershell
npm run build
cargo test --release --locked --no-default-features --features desktop,custom-protocol --manifest-path src-tauri/Cargo.toml
npm run tauri build
```

Đường dẫn kết quả dự kiến:
- EXE: `src-tauri\target\release\routelab.exe`
- NSIS installer: `src-tauri\target\release\bundle\nsis\*.exe`

Workflow GitHub Actions trong `.github/workflows/windows.yml` có thể chạy khi bạn đưa source lên repo của mình, cài dependencies, test và tạo installer. Chưa có lần chạy workflow xác nhận trong archive. Không có driver trong installer. Trong lần build đầu tiên cần Internet để tải crates/npm.

## Cập nhật qua GitHub

App tự kiểm tra và tải bản mới từ GitHub Releases khi khởi động và mỗi 6 giờ. Trạng thái, tiến độ và nút **Cập nhật và mở lại** nằm cuối cửa sổ. Phải dừng các cổng proxy, browser profile và engine trước khi cài. Bản 0.1.2 trở xuống cần cài một lần bản mới để thêm updater. Xem [UPDATING.md](UPDATING.md) để thiết lập khóa ký, GitHub Secrets và phát hành phiên bản mới.

## Chạy nền trong khay hệ thống

- Bấm **Chạy nền** ở góc trên bên phải hoặc nút **X** của cửa sổ. RouteLab ẩn cửa sổ nhưng vẫn giữ các cổng proxy, browser relay và engine đang chạy.
- Nhấn trái vào biểu tượng RouteLab ở khay hệ thống để mở lại. Nếu không thấy, mở nhóm biểu tượng ẩn cạnh đồng hồ Windows. Nhấn phải để chọn **Mở RouteLab** hoặc **Chạy nền**.
- Muốn tắt hẳn ứng dụng, nhấn phải biểu tượng rồi chọn **Thoát RouteLab (dừng proxy)**. Các kết nối qua RouteLab sẽ dừng; engine do RouteLab quản lý được dọn khi thoát.
- Tính năng này không tự khởi động cùng Windows. Sau khi thoát hẳn và mở lại, nhập lại mật khẩu proxy có xác thực và bật lại các cổng như trước.

## Chọn ứng dụng đang mở và đổi proxy

1. Mở RouteLab, chấp nhận UAC của Windows. App tự chuẩn bị engine/driver và lưu đường dẫn. Nếu Windows yêu cầu khởi động lại, khởi động lại máy rồi mở app; RouteLab tự tiếp tục.
2. Thêm proxy trong **Danh sách proxy**; proxy có xác thực cần nhập lại mật khẩu trong phiên hiện tại.
3. Vào **Ứng dụng đang mở**, bấm **Làm mới**, tìm và chọn cửa sổ. Kiểm tra PID và đường dẫn EXE trước khi chọn proxy.
4. Bấm **Áp dụng proxy cho ứng dụng**. RouteLab tự bật/khởi động lại engine nếu cần, sao lưu cấu hình ProxiFyre cũ và chuyển giao engine đang chạy. Thêm quy tắc có thể gián đoạn các kết nối đang định tuyến. Lỗi khởi chạy sẽ thử khôi phục cấu hình cũ và báo kết quả.
5. Kết nối lại trong ứng dụng để các kết nối TCP mới dùng proxy. Khi quy tắc TCP đã có trong engine, chọn proxy khác rồi áp dụng: cổng relay được giữ nguyên, các tunnel qua proxy cũ của quy tắc đó bị đóng, relay của quy tắc khác không bị đổi.

Phạm vi là **mọi tiến trình cùng đường dẫn EXE**, gồm mọi cửa sổ/profile Chrome dùng file đó. PID và thời điểm khởi chạy được xác minh trước khi áp dụng để tránh chọn nhầm tiến trình đã thoát hoặc PID bị tái sử dụng; engine không hỗ trợ tách từng PID/cửa sổ. Chỉ liệt kê cửa sổ có tiêu đề và đọc được đường dẫn. EXE con khác cần quy tắc riêng.

Quy tắc tạo tại đây chỉ TCP; áp dụng lên quy tắc TCP + UDP có sẵn sẽ chuyển nó sang TCP. Với Chrome/Edge/Brave, RouteLab tạo quy tắc Windows Firewall tạm chặn UDP của đúng EXE để QUIC không đi ngoài proxy, rồi làm mới riêng tiến trình NetworkService trong phiên desktop hiện tại. Cửa sổ/tab được giữ nguyên; tải xuống hoặc tác vụ mạng có thể bị gián đoạn. Hãy tải lại trang kiểm tra IP sau khi áp dụng. Với ứng dụng khác, kết nối trực tiếp cũ không tự chuyển và UDP có thể đi trực tiếp. DNS hệ thống vẫn có thể đi trực tiếp. Để tránh định tuyến kép, dừng Browser profiles và Proxy cho bot trước khi bật quy tắc engine cho Chrome/Edge/Brave; cũng phải dừng engine định tuyến trình duyệt trước khi mở các tính năng đó.

RouteLab kiểm tra Internet/IP qua upstream trước khi đổi quy tắc; proxy lỗi không thay thế đường đang dùng. IP kiểm tra qua relay không chứng minh IP thực tế của mọi giao thức trong app. Nếu làm mới mạng trình duyệt lỗi, giao diện báo cảnh báo riêng. Quy tắc Firewall thuộc nhóm `RouteLab Browser TCP`, tên theo UUID của rule; khi dừng engine sẽ được gỡ. Sau force-kill, chúng có thể còn tới khi mở lại RouteLab để tự dọn. App không bật Firewall toàn hệ thống; profile mạng đang dùng phải có Windows Firewall hoạt động để thực thi quy tắc UDP.

## Proxy cho Chrome do bot / Playwright tự mở

Mục **Proxy cho bot** cung cấp cổng SOCKS5 cố định trên `127.0.0.1` cho từng bot/profile. Chrome vẫn do tool của bạn khởi chạy với thư mục profile hiện có; RouteLab không mở, sao chép hay chỉnh sửa thư mục profile đó.

1. Thêm proxy đầu ra SOCKS5 hoặc HTTP CONNECT trong **Danh sách proxy**, gồm tài khoản/mật khẩu nếu cần.
2. Vào **Proxy cho bot** → **Thêm mới**. Đặt tên, ví dụ `selenium_chrome_profile`, chọn cổng `10801` và proxy đầu ra. Mỗi bot/profile dùng một cổng khác nhau.
3. Nhấn **Bật cổng**. Nếu cổng đang được ứng dụng khác sử dụng, RouteLab báo lỗi và không đổi sang cổng ngẫu nhiên.
4. Mở **Cấu hình Playwright** ở dòng đó để sao chép đoạn tích hợp. Với tool có `launch_kwargs`, thêm ngay sau khối khai báo dict, trước lời gọi `launch_persistent_context`:

```python
launch_kwargs["proxy"] = {
    "server": "socks5://127.0.0.1:10801"
}
```

Giữ nguyên `user_data_dir` trỏ đến thư mục cũ, ví dụ `C:\Users\nguye\Desktop\New folder\auto_cmt-Playwright\selenium_chrome_profile`. Bot không cần biết tài khoản/mật khẩu proxy đầu ra. Các giá trị này chỉ được nhập trong RouteLab. Không cần bật extension.

5. Giữ RouteLab chạy và khởi động bot. Mở `https://api.ipify.org` trong chính Chrome của bot để kiểm tra IP.
6. Dùng **Sửa / Đổi proxy** để chọn proxy khác. Cổng giữ nguyên; RouteLab ngắt các kết nối đến proxy cũ. Chạy lại bot để thiết lập các kết nối mới. Tắt cổng trước khi đổi số cổng hoặc xóa cấu hình.

Cấu hình cổng được lưu tương thích với database cũ, nhưng cổng không tự bật sau khi mở lại RouteLab. Proxy có xác thực cần nhập lại mật khẩu mỗi lần mở ứng dụng. Khi tắt cổng, các tunnel đang chạy cũng đóng. Cổng chỉ lắng nghe trên loopback IPv4, hỗ trợ SOCKS5 CONNECT TCP, không hỗ trợ UDP. Cổng cục bộ không yêu cầu xác thực; các process khác trên cùng máy cũng có thể sử dụng nó. Đây không phải bộ chặn mọi đường kết nối/DNS/UDP của Chrome.

## 3. Sử dụng proxy và profile

1. Vào **Danh sách proxy** → Thêm mới.
2. Nhập protocol, host, port và username/password nếu có. Host chỉ chứa địa chỉ, không nhập dạng URL hoặc kèm port.
3. Bấm Kiểm tra: thực hiện HTTPS tới api.ipify.org qua chính relay và upstream. IP hiển thị là IP public được endpoint trả về; dịch vụ đó sẽ thấy IP của proxy.
4. Vào Browser profiles → Thêm mới → đặt tên, chọn proxy và nhập đường dẫn tuyệt đối tới trình duyệt. Ví dụ:
   - `C:\Program Files\Google\Chrome\Application\chrome.exe`
   - `C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe`
5. Tạo hai profile với proxy khác nhau rồi nhấn Mở cho từng profile.
6. Trong mỗi cửa sổ, truy cập https://api.ipify.org và so sánh IP. Dữ liệu đăng nhập/cookies không dùng chung.
7. Đóng browser theo cách bình thường hoặc bấm Dừng (taskkill /T /F có thể mất dữ liệu chưa lưu).
8. Để thay proxy, dừng profile/engine, sửa cấu hình và khởi động lại. Không chỉnh sửa profile đang chạy; không mở profile UUID ngoài RouteLab.

HTTP CONNECT chỉ hoạt động nếu upstream cho phép CONNECT tới port đích (một số proxy chỉ cho port 443). HTTPS tới trang đích vẫn được kiểm tra TLS như bình thường. Kết nối tới upstream HTTP/SOCKS không được mã hóa riêng, kể cả thông tin xác thực; chỉ dùng proxy tin cậy.

## 4. Bật per-application routing trên Windows

RouteLab mặc định yêu cầu Administrator khi mở và tự chuẩn bị engine. Nếu đã có ProxiFyre, app nhận diện bản cài mặc định hoặc đường dẫn trong dịch vụ; nếu thiếu, tải bộ cài chính thức đã ghim SHA-256 và cài prerequisite. Không cần nhập đường dẫn, dừng dịch vụ hay sửa/xóa `app-config.json` thủ công.

Khi dùng định tuyến, RouteLab tự tạm dừng ProxiFyre đang chạy, chuyển cấu hình cũ sang `routelab-backups/app-config-<UUID>.json`, ghi cấu hình riêng rồi bật engine. Khi dừng, khôi phục nguyên trạng cấu hình cũ và engine/dịch vụ trước đó. Nhật ký bền vững và khóa file giúp tự phục hồi sau crash; Windows Job Object dừng engine do RouteLab tạo nếu app chết. Các bản sao lưu giữ thông tin gốc, bao gồm credential nếu có, và kế thừa quyền của thư mục engine.

Windows vẫn có thể yêu cầu chấp nhận UAC hoặc khởi động lại máy. RouteLab không tắt UAC và không tự reboot. Sau khi reboot và mở app, việc chuẩn bị tự tiếp tục. Khi mạng/installer lỗi tạm thời, app tự thử lại với thời gian chờ tăng dần. Chi tiết và nguồn bộ cài: [ENGINE_SETUP.md](ENGINE_SETUP.md).

ProxiFyre và Windows Packet Filter vẫn là phần mềm độc lập, không được nhúng vào bộ cài RouteLab; nguồn và điều khoản ở [ProxiFyre](https://github.com/wiresock/proxifyre) và [Windows Packet Filter](https://github.com/wiresock/ndisapi). Driver có thể thay đổi đường kết nối mạng; kiểm tra IP trong chính app đích sau khi áp dụng. Trạng thái tiến trình không chứng minh IP thực tế.

Ví dụ rule: `C:\Apps\curl\curl.exe` → proxy A; `C:\Tools\another-client.exe` → proxy B. Quy tắc của engine dùng path matching upstream (không bảo đảm exact match); kiểm thử tránh tên/đường dẫn trùng, và thêm rule cho mọi child EXE phát sinh nếu cần. RouteLab/ProxiFyre luôn được loại trừ để tránh routing loop. Chrome/Edge/Brave được bỏ loại trừ khi có quy tắc bật cho trình duyệt tương ứng; khi đó không dùng đồng thời Browser profiles hoặc Proxy cho bot. Mọi quy tắc chỉ TCP dùng relay cục bộ để hỗ trợ đổi proxy mà không đổi cấu hình engine.

**Lưu ý mật khẩu:** app-config.json của engine dùng plain text theo schema ProxiFyre. RouteLab tự khôi phục cấu hình cũ khi dừng và lần mở sau crash; không lưu thư mục này vào cloud hoặc repo. Phải dùng ACL hạn chế truy cập. Không dùng mật khẩu quan trọng. RouteLab không lưu password trong DB, nên nhập lại khi khởi động app; để trống username nếu không xác thực. Khi chỉnh proxy, trường password trống giữ secret cũ trong phiên nếu thông tin endpoint/username không đổi.

## 5. Giới hạn và kiểm thử bắt buộc

- Chỉ browser relay TCP CONNECT; không UDP, SOCKS BIND/UDP ASSOCIATE, TLS tới proxy, SOCKS4, PAC.
- Cổng loopback dành cho local OS user, không xác thực client cục bộ. Không dùng trên máy chia sẻ với người dùng/process không tin cậy.
- Browser proxy config không có DIRECT fallback, QUIC tắt và hạn chế WebRTC UDP. Tuy nhiên browser flags không phải firewall; loopback/local bypass, DNS resolver/policy, extensions, updater, IPv6 và child process có thể tạo lưu lượng ngoài proxy. Không đảm bảo chống leak; kiểm thử trước khi dùng dữ liệu thật.
- ProxiFyre hỗ trợ TCP/UDP và IPv4/IPv6 tùy version/điều kiện upstream. Adapter chưa ép DNS policy toàn hệ thống để không sửa DNS ngoài phạm vi. DNS có thể đi trực tiếp, fragmented IPv6 và traffic không xác định process có thể bypass. Không tuyên bố kill switch.
- Khi engine dừng hoặc lỗi, app đích có thể đi trực tiếp. Dừng ứng dụng đích trước; không dùng MVP với yêu cầu fail-closed nghiêm ngặt.
- Browser PID tracking không phải Windows Job Object. Nếu browser khởi động lại/parent thoát hoặc profile đang bị lock, trạng thái có thể mất đồng bộ. Đóng browser, rồi mở lại từ RouteLab. Khi RouteLab thoát relay cũng kết thúc; browser có thể vẫn mở nhưng proxy không hoạt động.
- Engine được giới hạn vòng đời bằng Windows Job Object; quá trình chuyển giao dịch vụ/console và phục hồi driver thực tế vẫn cần kiểm thử trong Windows VM.
- Chưa có traffic monitor, proxy rotation, import hàng loạt, DPAPI/Credential Manager, UI chọn file và Windows service riêng. Chưa có production code signing.
- Bản 0.1.7: 37 test Rust và 3 test manifest đạt. Đã xác nhận IP thật qua upstream, relay và một tab Edge TCP mới; kiểm tra reconnect bằng worker giả lập giữ nguyên main/renderer. Tạo/gỡ quy tắc Firewall và tự hồi phục NetworkService Edge thật vẫn cần kiểm thử với quyền admin. Xem TESTING.md, VALIDATION.md và ENGINE_SETUP.md.

## Cấu trúc source

```
src/
  main.tsx          React UI
  api.ts            Typed Tauri invokes
  types.ts          Shared UI model
  style.css         Layout
src-tauri/src/
  lib.rs            Tauri init
  commands.rs       IPC, runtime state
  model.rs          Models, validation
  store.rs          SQLite
  browser.rs        Browser process manager
  applications.rs   Native Windows window/process picker and identity verification
  app_routing.rs    Executable rule planning for the running-app picker
  engine_setup/     Verified official bootstrapper download, UAC and setup status
  routing.rs        ProxiFyre configuration / process adapter
  proxy/
    upstream.rs     SOCKS5 / HTTP CONNECT handshake
    relay.rs        Local SOCKS5 acceptor + tunnel
    checker.rs      Proxy egress IP check
src-tauri/tests/
  proxy_protocols.rs
```

## Định hướng production

Tách privileged Windows service khỏi GUI thường; mô hình IPC có xác thực; quản lý process bằng Windows Job Objects/tracking; proxy auth bằng DPAPI/Credential Manager; fail-closed WFP policy theo executable/PID; đo DNS/IPv6/UDP leak; ký driver/installer; thêm log có redaction, test integration trên Windows VM; sau đó import/export, rotation và traffic stats.
