# Kiểm thử RouteLab

## Automated
```powershell
npm ci
npm run build
cargo test --release --locked --no-default-features --features desktop,custom-protocol --manifest-path src-tauri/Cargo.toml
node --test scripts/release.test.mjs
```
Rust tests dùng listener loopback mô phỏng upstream, không cần Internet hoặc driver:
- SOCKS5 username/password, domain, tunnel hai chiều
- HTTP CONNECT Basic auth, không nuốt byte payload ngay sau header
- authentication failure
- SQLite không serialize mật khẩu
- chặn header injection, IPv6 address encoding
- sinh config định tuyến SOCKS5 và HTTP CONNECT qua relay, từ chối UDP với HTTP CONNECT
- proxy cho bot: cổng cố định, báo cổng bị chiếm, bật/tắt/bật lại và đóng tunnel khi tắt
- đổi proxy đầu ra khi đang bật, giữ nguyên cổng và đóng tunnel đến proxy cũ
- từ chối đổi/xóa cổng đang bật và proxy thiếu mật khẩu, giữ proxy đang chạy nguyên vẹn khi cấu hình bị từ chối
- SOCKS5 cục bộ chuyển tiếp qua HTTP CONNECT có xác thực
- đọc database cũ, lưu cấu hình cổng mới, không lưu mật khẩu và chặn cấu hình vòng lặp loopback
- updater: từ chối cài khi cổng proxy đang chạy mà không ngắt SOCKS5; khóa khởi chạy trong lúc cài và mở khóa khi cài thất bại
- release: tạo đúng manifest HTTPS cho asset có chữ ký; từ chối sai tag/phiên bản, thiếu chữ ký và sai tên asset
- ứng dụng đang mở: xác minh PID/thời điểm/đường dẫn, từ chối tiến trình đã thoát, bỏ chính RouteLab, nhóm cửa sổ theo PID
- tạo/cập nhật quy tắc cùng EXE không trùng lặp (không phân biệt hoa thường hoặc dấu phân cách); giữ ID và chuyển sang TCP
- TCP SOCKS5/HTTP đều dùng relay ổn định, không đưa credential TCP vào cấu hình engine; quy tắc trình duyệt bỏ loại trừ tương ứng
- đổi relay của một ứng dụng đóng tunnel cũ của nó, giữ process engine, cổng relay và tunnel ứng dụng khác (engine được thay bằng child vô hại, không gọi driver)
- xung đột quy tắc trình duyệt với Proxy cho bot bị từ chối, relay đang bật vẫn dùng được
- cài engine: kiểm tra môi trường Windows chỉ đọc, mã thoát thành công/hủy/lỗi/reboot, ngăn dùng driver sai kiến trúc và tiếp nhận cấu hình/dịch vụ có sẵn
- tải engine qua máy chủ loopback: chỉ nhận đúng kích thước/SHA-256, dọn file tải dở, từ chối file bị sửa; giữ handle Windows để chặn thay file sau khi xác minh
- khóa runtime trong lúc cài engine, chặn cài cập nhật app, không lưu đường dẫn khi thất bại; lỗi lưu cấu hình cũng phải giải phóng khóa
- từ chối cài engine khi proxy cho bot đang chạy, xác nhận relay đó vẫn bắt tay SOCKS5 được

Chạy build Tauri sau cùng để file EXE chạy trực tiếp giữ giao diện đã đóng gói. Kiểm tra chữ ký bộ cài bằng example `verify_update`; helper cũng xác nhận bộ cài bị sửa một byte bị từ chối.

Windows x64, bản 0.1.7: 37 test Rust và 3 test Node manifest đều đạt. Test bộ cài dùng payload mô phỏng, không nâng quyền hay cài driver. Cài thực tế, UAC, restart Windows và IP đích cần xác minh trên VM. Xem VALIDATION.md và ENGINE_SETUP.md.

## Kiểm thử thủ công còn lại
- [ ] VM Windows x64 sạch: mở app và chấp nhận UAC; xác minh engine tự cài/nhận diện và đường dẫn tự lưu mà không bấm cài hay nhập đường dẫn.
- [ ] Hủy UAC, mất mạng, sai payload, Windows Installer bận: báo lỗi, cho thử lại, không lưu đường dẫn thành công giả.
- [ ] Prerequisite yêu cầu reboot: không tự reboot; restart Windows rồi mở app để tự hoàn tất. Mở lại riêng RouteLab trước khi reboot phải vẫn báo cần restart Windows.
- [ ] Đang tải/cài: bấm X ẩn, khôi phục từ khay; Thoát bị ngăn tới khi nhận được kết quả cài.
- [ ] ProxiFyre có cấu hình riêng/dịch vụ ở đường dẫn khác: tự nhận diện; áp dụng proxy sao lưu, chuyển giao, khi dừng khôi phục cấu hình và trạng thái cũ.
- [ ] Cài driver/ProxiFyre và chạy elevated; chọn một EXE đang mở, áp dụng proxy, mở kết nối TCP mới và kiểm tra IP trong chính app đó.
- [ ] Hai EXE qua hai proxy thật: đổi proxy một EXE, kiểm tra IP mới của nó và tunnel EXE còn lại không gián đoạn.
- [ ] Thêm quy tắc khi engine đang chạy: tự restart khi cần; thử lỗi engine và xác nhận báo kết quả khôi phục cấu hình cũ.
- [ ] Kiểm tra Chrome nhiều profile dùng cùng EXE chịu cùng quy tắc; đo riêng UDP/QUIC/DNS vì có thể bypass quy tắc TCP.
- [ ] Kiểm tra nút X ẩn cửa sổ; nhấn trái biểu tượng khay hệ thống để khôi phục, nhấn phải chọn Thoát RouteLab để dừng hẳn.
- [ ] Bật proxy với upstream thật rồi ẩn/khôi phục cửa sổ; xác nhận bot vẫn dùng được proxy trong lúc chạy nền.
- [ ] Cài installer; lưu cấu hình, restart app và kiểm tra DB.
- [ ] Tạo proxy SOCKS5 (không auth và có auth), proxy HTTP CONNECT (có auth); test IP và proxy lỗi; nhập sai password phải báo lỗi.
- [ ] Tạo 2 profiles Chrome khác UUID. Mở đồng thời, so sánh IP public với IP từ proxy check; cookie đăng nhập phải độc lập.
- [ ] Mất kết nối upstream, browser request qua relay phải lỗi; kiểm tra rò DNS / WebRTC / QUIC / IPv6 bằng capture.
- [ ] Thử hai EXE không phải Chromium với hai proxy SOCKS5 khác, IP lần lượt phù hợp. Một EXE không có rule giữ đường kết nối direct.
- [ ] Thử một EXE với HTTP CONNECT qua local relay, TCP; UDP không được hỗ trợ.
- [ ] Đo TCP, UDP, DNS, IPv6 riêng, thử UDP upstream không hỗ trợ ASSOCIATE.
- [ ] Dừng engine, quan sát app đích có thể direct (MVP không kill switch). Xác minh cấu hình gốc được khôi phục và bản sao lưu còn nguyên.
- [ ] Kiểm tra crash, thoát RouteLab, restart, browser parent process thoát; dọn process/file dư nếu cần.
- [ ] Khi bật engine, thử profile Chromium với quyền thường ở phiên chạy riêng thích hợp; chưa có privileged service tách biệt, không khuyến nghị browser elevated.
- [ ] Kiểm tra logs upstream không chứa credential trước khi chia sẻ.

Test mới: sao lưu/khôi phục byte-for-byte, bảo toàn chỉnh sửa đồng thời, phục hồi journal sau crash, từ chối đường dẫn backup không hợp lệ và backup bị sửa; Job Object đóng phải dừng child do test tạo. Các test này không tác động dịch vụ/driver thật. Production build bật feature mặc định admin-manifest; scripts/verify-admin.ps1 kiểm tra resource của EXE bằng mt.exe. Không chạy production EXE trong kiểm thử tự động vì nó yêu cầu UAC và tự chuẩn bị driver.

Bản 0.1.7: test lifecycle BrowserNetwork dùng runner giả, xác nhận tạo journal, dọn sau lỗi/crash và chỉ chọn browser TCP. Đã kiểm tra script PowerShell bằng AST, phát hiện worker Edge thật chỉ đọc, và chạy reconnect script trên EXE msedge.exe giả do test tạo: chỉ worker mạng bị dừng, main và renderer còn sống. Không chạy script tạo/gỡ Firewall trên máy.

- [ ] Chạy elevated, áp dụng browser TCP: tạo đúng một rule UDP Block của đúng EXE; QUIC không đi trực tiếp; mở lại request IPv4/IPv6 và so IP.
- [ ] Chuyển proxy: giữ tab/window, chỉ NetworkService trong session hiện tại làm mới; không dừng browser main/renderer/utility khác.
- [ ] Dừng engine/gặp lỗi/force-kill rồi mở lại: dọn đúng rule UUID và program do app tạo, giữ Firewall rules khác.
- [ ] Firewall profile đang dùng tắt hoặc policy chặn local rules: báo lỗi; không tự bật profile hay báo IP đã đổi.
