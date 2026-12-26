RouteLab 0.1.13

- Danh sách proxy cho phép sửa và xóa khi đang chạy. Khi đổi kết nối đang dùng, RouteLab thử proxy mới trước khi lưu. Đổi sang HTTP CONNECT sẽ chuyển các quy tắc liên quan sang TCP.
- Xóa proxy sẽ xóa các quy tắc, cấu hình profile và cổng bot gắn với proxy đó. Dữ liệu trình duyệt trên ổ đĩa được giữ lại. Profile và cổng đang mở dùng mạng mặc định qua cổng tạm đến khi dừng hoặc thoát RouteLab.
- Nút Xóa trong Định tuyến ứng dụng chỉ xóa quy tắc của ứng dụng đó. Nếu engine phải khởi động lại, các kết nối khác có thể tạm đi trực tiếp.

RouteLab 0.1.12

- Chọn Dùng IP mặc định trong Ứng dụng đang mở hoặc Định tuyến ứng dụng để gỡ quy tắc của một ứng dụng, giữ lại proxy đã lưu.
- RouteLab tự dừng engine khi gỡ quy tắc cuối đang bật. Nếu còn quy tắc hoạt động, RouteLab khởi động lại engine và kết nối có thể tạm thời đi trực tiếp.
- Khi engine đã dừng, bạn có thể xóa quy tắc đã lưu mà không cần bật lại engine.
- Chuyển phần cập nhật xuống cuối thanh bên trái. Bạn có thể kiểm tra và cài bản mới tại đây từ mọi tab.

RouteLab 0.1.11

- Sửa lỗi báo đang dùng bản mới nhất khi bộ nhớ đệm vẫn trỏ đến bản GitHub cũ. Mỗi lần kiểm tra tự động hoặc bấm Kiểm tra cập nhật đều yêu cầu thông tin mới.
- Giữ nguyên bước xác minh chữ ký và phiên bản bộ cài trước khi cho phép cập nhật.

RouteLab 0.1.10

- Sửa trường hợp Edge, Chrome hoặc Brave báo ERR_CONNECTION_RESET khi proxy từ chối đích IPv6. RouteLab thử kết nối IPv6 qua proxy trước khi bật IPv6 cho quy tắc trình duyệt TCP.
- Nếu chưa xác minh được IPv6, trình duyệt dùng IPv4 qua proxy. Trang chỉ có IPv6 sẽ không truy cập được ở chế độ này. Cấu hình IPv6 của Windows và các ứng dụng khác giữ nguyên.
- Xem chế độ IP trong mục Ứng dụng đang mở. Khi đổi giữa hai chế độ, RouteLab khởi động lại engine, có thể gián đoạn kết nối đang dùng.

RouteLab 0.1.9

- Khi khởi động engine với quy tắc trình duyệt TCP, RouteLab chờ ProxiFyre mở cổng rồi mới làm mới kết nối. Cửa sổ và tab vẫn mở, nhưng tác vụ mạng có thể bị gián đoạn.
- Mục Ứng dụng đang mở hiển thị số kết nối TCP qua proxy và số lần kết nối thất bại. Bộ đếm bắt đầu lại khi đổi proxy.
- Thêm nút sao chép liên kết kiểm tra IP cho Chrome, Edge và Brave. IP kiểm tra riêng proxy có thể khác IP trong trình duyệt nếu dùng proxy xoay.
- Vẫn chặn UDP khi dùng quy tắc chỉ TCP. Nếu gặp ERR_QUIC_PROTOCOL_ERROR, thử tải lại trang bằng Ctrl + Shift + R.

RouteLab 0.1.8

- Khi khởi động, RouteLab tự hoàn tất dọn dẹp nếu quy tắc tường lửa cũ đã bị xóa.
- Nếu Windows không cho đọc hoặc gỡ quy tắc, RouteLab giữ thông tin để thử lại và hiển thị chi tiết lỗi hoặc mã thoát của PowerShell.

RouteLab 0.1.7

- Sửa trường hợp Edge/Chrome/Brave vẫn giữ kết nối trực tiếp trước khi bật engine: sau khi áp dụng proxy, tự làm mới riêng tiến trình NetworkService, giữ nguyên cửa sổ/tab.
- Quy tắc trình duyệt chỉ TCP có quy tắc Windows Firewall tạm chặn UDP để QUIC không đi ngoài proxy. Không tự bật/tắt Firewall toàn hệ thống; báo lỗi nếu profile mạng đang dùng không cho thực thi bảo vệ.
- Gỡ quy tắc UDP do RouteLab tạo khi dừng engine; journal lưu chính xác ID/program để tự dọn sau crash ở lần mở tiếp theo.
- Kiểm tra truy cập Internet/IP qua proxy trước khi thay đổi quy tắc. Hiển thị IP kiểm tra và báo riêng nếu chưa làm mới được mạng trình duyệt; không coi process đang chạy là bằng chứng IP ứng dụng đã đổi.
- Làm mới kết nối có thể gián đoạn tải xuống/tác vụ mạng. Sau khi áp dụng, tải lại trang kiểm tra IP. DNS hệ thống vẫn có thể đi trực tiếp; chưa có kill switch.

Giữ các tính năng từ 0.1.6:

- Mở RouteLab mặc định yêu cầu quyền Administrator qua UAC; không cần chọn Run as administrator.
- Tự chuẩn bị engine/driver khi mở app, nhận diện bản đã cài và tự lưu đường dẫn. Tự thử lại khi lỗi tạm thời, tự tiếp tục sau khi khởi động lại Windows và mở app.
- Bỏ lỗi chặn khi đã có app-config.json: tự sao lưu nguyên cấu hình, dùng cấu hình RouteLab trong phiên định tuyến và khôi phục khi dừng.
- Tự chuyển giao engine/dịch vụ ProxiFyre có sẵn, khôi phục trạng thái trước đó khi dừng; Windows Job Object dừng child engine khi app chết.
- Thêm journal/khóa file để tự phục hồi cấu hình sau crash, giữ lại chỉnh sửa đồng thời và ngăn hai phiên tranh cùng thư mục engine.
- Bỏ bước nhập đường dẫn engine và xác nhận restart: chọn ứng dụng/proxy rồi áp dụng, app tự bật/restart engine khi cần.
- Windows vẫn có thể yêu cầu chấp nhận UAC hoặc khởi động lại máy; không tắt UAC và không tự reboot.

Giữ các tính năng từ 0.1.5:

- Thêm Tải và cài engine trong Cài đặt engine và Ứng dụng đang mở.
- Tự tải bộ cài ProxiFyre 2.10.0 x64 chính thức, kiểm tra kích thước/SHA-256 trước khi gọi UAC; bộ cài xử lý driver Windows Packet Filter và Visual C++ còn thiếu.
- Hiển thị trạng thái môi trường, tiến độ tải, lỗi, đường dẫn log và yêu cầu khởi động lại Windows; không tự reboot.
- Sau khi xác nhận engine/driver sẵn sàng, tự lưu đường dẫn. Có thể dùng engine đã cài mà không tải lại.
- Khóa thao tác proxy/cập nhật trong lúc cài; bảo toàn cấu hình ProxiFyre có sẵn và xử lý hủy UAC để thử lại.
- Cài tự động hỗ trợ Windows x64 Intel/AMD; .NET Framework 4.7.2 trở lên cần có sẵn. Áp dụng quy tắc vẫn cần RouteLab chạy với quyền Administrator.

Giữ các tính năng từ 0.1.4:

- Thêm Ứng dụng đang mở: tìm theo tên cửa sổ, PID và đường dẫn EXE, chọn proxy rồi áp dụng.
- Xác minh PID, thời điểm khởi chạy và đường dẫn trước khi áp dụng; báo lỗi khi ứng dụng đã thoát hoặc thay đổi.
- Đổi proxy TCP cho quy tắc đang chạy qua relay ổn định, không khởi động lại engine; ngắt tunnel cũ của riêng quy tắc đó.
- Thêm quy tắc khi engine chạy cần cho phép khởi động lại; thử khôi phục cấu hình cũ nếu khởi chạy thất bại.
- Cho phép quy tắc engine cho Chrome/Edge/Brave; chặn dùng đồng thời với Browser profiles/Proxy cho bot để tránh định tuyến kép.
- Cần ProxiFyre, Windows Packet Filter và quyền Administrator. Phạm vi là mọi tiến trình cùng EXE, không tách từng PID/profile. Chỉ TCP; UDP/QUIC và DNS có thể đi trực tiếp. Kết nối trực tiếp có sẵn cần mở lại trong ứng dụng.

Giữ các tính năng từ 0.1.3:

- Tự kiểm tra GitHub Releases khi mở app và mỗi 6 giờ, kể cả khi chạy nền.
- Tải bản mới trong nền và xác minh chữ ký trước khi cho phép cài.
- Cập nhật và mở lại ngay trong ứng dụng; giữ dữ liệu cấu hình đã lưu.
- Chặn cài khi còn cổng proxy, browser profile hoặc engine hoạt động.
- Chuẩn hóa bản chạy trực tiếp để luôn dùng giao diện đóng gói, không phụ thuộc server phát triển.
- Sau khi cập nhật, nhập lại mật khẩu proxy và bật lại các cổng để tiếp tục dùng bot.
