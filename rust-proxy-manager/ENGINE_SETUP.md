# Cài engine tự động

Mở RouteLab và chấp nhận UAC của Windows. App tự kiểm tra và chuẩn bị engine ngay sau khi mở: nhận diện bản ProxiFyre có sẵn ở Program Files hoặc đường dẫn đăng ký trong dịch vụ, hoặc tải/cài bản chính thức khi thiếu. App tự lưu đường dẫn; không cần nhập đường dẫn hay bấm cài. Mất mạng/lỗi tạm thời sẽ tự thử lại sau 15/45/120 giây, rồi mỗi 5 phút. Nếu các proxy/profile đang hoạt động, chờ runtime rảnh rồi tiếp tục; không tiêu hao lượt chờ vì đang bận.

EXE production nhúng manifest `requireAdministrator`, `uiAccess=false`; không cần chọn Run as administrator thủ công. UAC vẫn do Windows quản lý. Bộ cài ghi log ở `%LocalAppData%\com.routelab.proxy\engine-setup`. RouteLab và ProxiFyre có bộ cài độc lập trong Apps & features; gỡ RouteLab không tự gỡ driver dùng chung. Chuẩn bị xong engine không tự chọn proxy/định tuyến cho mọi ứng dụng: bạn chọn ứng dụng và proxy rồi bấm áp dụng.

## Bản được tích hợp

- ProxiFyre **2.10.0**, Windows x64 Intel/AMD. Không dùng bộ cài/driver x64 trên ARM64.
- Nguồn: [ProxiFyre v2.10.0](https://github.com/wiresock/proxifyre/releases/tag/v2.10.0).
- Asset: `ProxiFyre-2.10.0-win-x64-setup.exe`, **3,023,638 byte**.
- SHA-256 từ metadata asset chính thức: `b8e2dcbb63845fe951e20849d649fba51b3c9b049b02f49d844a902975cd09e7`.
- URL cố định: `https://github.com/wiresock/proxifyre/releases/download/v2.10.0/ProxiFyre-2.10.0-win-x64-setup.exe`.
- [Tài liệu bộ cài theo đúng tag](https://github.com/wiresock/proxifyre/blob/v2.10.0/docs/installer.md), [cấu hình gói prerequisite](https://github.com/wiresock/proxifyre/blob/v2.10.0/ProxiFyre.Bundle/Bundle.wxs).

Online bootstrapper tải prerequisite khi cần; không phải bộ cài offline. Nó quản lý Visual C++ và Windows Packet Filter, kiểm tra các gói theo metadata của upstream. .NET Framework 4.7.2 trở lên phải có sẵn; nếu thiếu, RouteLab báo cài qua Windows Update. ProxiFyre dùng AGPL-3.0; driver và Visual C++ có điều khoản riêng. Bộ cài ProxiFyre không có chữ ký Authenticode, nên UAC có thể hiện Unknown publisher. RouteLab xác minh SHA-256 đã ghim, không tắt UAC hoặc bỏ qua cảnh báo Windows.

Đổi phiên bản engine cần cập nhật đồng thời URL, tên, kích thước và SHA-256 trong `src-tauri/src/engine_setup/mod.rs`, kiểm tra asset và prerequisite theo tag mới, chạy test và thử trên VM sạch. App không tự chạy binary chỉ dựa vào thông tin `latest` từ mạng.

## Xử lý lỗi và trạng thái

- Chờ khi engine, browser profile, proxy cho bot hoặc cập nhật app đang hoạt động. Không ngắt relay để chuẩn bị engine ở nền.
- Có `app-config.json` hoặc dịch vụ ở thư mục khác không còn chặn chuẩn bị. Khi áp dụng định tuyến, tự tạm dừng ProxiFyreService/console trước, sao lưu cấu hình nguyên byte vào `routelab-backups/app-config-<UUID>.json`, rồi tạo cấu hình RouteLab. Khi dừng, khôi phục file gốc và trạng thái engine/dịch vụ trước đó. Bản console được mở lại từ cùng EXE với cấu hình tại thư mục cũ; các tham số CLI tùy biến không được phục hồi.
- Khóa file bảo vệ hai phiên RouteLab cùng dùng một thư mục engine. Không dừng engine của một phiên RouteLab khác. Nhật ký được ghi/sync trước khi di chuyển file gốc; sau crash, tự phục hồi ở lần mở/áp dụng tiếp theo. Bản sao lưu và chỉnh sửa đồng thời được giữ lại, không in credential vào UI/log. Tên file trong journal được kiểm tra để không đi ra ngoài thư mục backup.
- Windows Job Object gắn vòng đời engine do RouteLab tạo với app: app bị kết thúc thì engine cũng dừng. Cấu hình gốc phục hồi ở phiên sau; trạng thái dịch vụ đã tạm dừng trước một crash không tự phục hồi ngay khi app bị kill.
- Tải có giới hạn kích thước/thời gian. File tải lỗi/bị sửa bị từ chối và file dở được dọn. Cache hợp lệ được tái sử dụng; file đã xác minh được giữ handle không cho ghi/xóa trong lúc nâng quyền và cài.
- Hủy UAC/cài đặt, tải lỗi, Windows Installer bận hoặc lỗi cài đều báo rõ; không lưu đường dẫn giả thành công. Nếu lỗi lưu cấu hình sau khi cài, giải phóng khóa thao tác và cho thử kết nối lại.
- Mã `3010`/`1641` hiển thị **Cần khởi động lại Windows**, không tự reboot và không nhận engine sẵn sàng. Lưu marker theo phiên boot; sau khi restart và mở app, tự tiếp tục kiểm tra/lưu đường dẫn.
- Bấm X vẫn ẩn xuống khay. App từ chối thoát hẳn khi luồng cài đang hoạt động để không bỏ mất kết quả bộ cài.

## Kiểm thử

Test tự động không cài driver: tải qua HTTP loopback mô phỏng, xác minh hash/kích thước, từ chối file bị sửa/tải dở, kiểm tra khóa file Windows, mã thoát thành công/lỗi/reboot, kiểm tra môi trường Windows chỉ đọc, khóa runtime và bảo toàn relay đang chạy. Test cấu hình chứng minh khôi phục nguyên byte, bảo toàn chỉnh sửa đồng thời, phục hồi sau crash, từ chối backup/journal không hợp lệ. Test Job Object chỉ dùng một child PowerShell vô hại do test tạo.

Feature `admin-manifest` bật mặc định cho production. Test Rust dùng `--no-default-features --features desktop,custom-protocol` để không hiện UAC; chạy Tauri build sau cùng để có EXE production đúng. `scripts/verify-admin.ps1` trích resource manifest của EXE bằng Windows SDK mt.exe và yêu cầu `requireAdministrator`, `uiAccess=false`. Không launch production trong kiểm thử không giám sát vì nó sẽ yêu cầu UAC và chuẩn bị engine tự động.

Cần thử trên VM Windows x64 sạch: download thật, chấp nhận/hủy UAC, cài thiếu prerequisite, restart khi được yêu cầu, bấm thử lại, xác nhận driver/engine và đường dẫn đã lưu, rồi kiểm tra IP trong ứng dụng đích. Phiên làm việc này chưa cài driver lên máy; lệnh tải bộ cài thật để xác minh bị automatic approval review chặn với thông báo `blocked by policy`. Không suy ra cài đặt thực tế đã được kiểm chứng từ các test mô phỏng.

## Mạng trình duyệt từ 0.1.7

Khi bật quy tắc TCP cho Chrome/Edge/Brave, app tạo Windows Firewall Outbound UDP Block theo đúng executable để QUIC không bypass TCP. Không đổi cấu hình proxy toàn hệ thống hoặc bật/tắt Firewall profile. Profile mạng đang hoạt động phải có Firewall bật; nếu không, thao tác bị từ chối. Group `RouteLab Browser TCP`, rule name `RouteLab-Browser-TCP-<UUID>`. Journal `routelab-browser-network.json` đặt cạnh engine, được ghi/sync trước tạo rule; dừng engine gỡ rule, force-kill để lại journal và lần mở sau tự dọn dưới khóa ConfigLease. Các rule có owner/program khác không bị xóa.

Sau preflight xác minh proxy truy cập HTTPS/IP được, app đổi rule/relay rồi làm mới utility process `--type=utility --utility-sub-type=network.mojom.NetworkService` của đúng browser EXE, cùng session desktop và có parent cùng EXE. Kiểm tra thời điểm tạo/PID và image trước khi stop; không đóng main process/tab/renderer. Helper dùng PowerShell inbox với PSModulePath giới hạn vào module Windows, mọi input đi qua environment JSON, không ghép executable path thành mã PowerShell. Tác vụ mạng đang chạy có thể gián đoạn; tải lại trang IP sau khi xong.

IP preflight là IP qua proxy kiểm tra, không phải bằng chứng mọi giao thức của ứng dụng đã chuyển. Lỗi reconnect được trả riêng thành cảnh báo; DNS hệ thống và traffic ngoài phạm vi vẫn có thể đi trực tiếp. Không có kill switch.
