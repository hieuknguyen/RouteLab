# Cập nhật RouteLab qua GitHub Releases

Endpoint của ứng dụng:

`https://github.com/hieuknguyen/RouteLab/releases/latest/download/latest.json`

Backend kiểm tra khi mở app và mỗi 6 giờ, kể cả khi cửa sổ đã ẩn. Bản mới được tải trong nền và xác minh chữ ký Tauri. Khi sẵn sàng, chọn **Cập nhật và mở lại**. Phải dừng tất cả cổng proxy, browser profile và engine trước khi cài. Dữ liệu SQLite giữ nguyên; sau khi mở lại, nhập lại mật khẩu proxy và bật lại các cổng.

## Cài lần đầu

Bản 0.1.2 trở xuống chưa có updater. Cài bộ cài 0.1.3 một lần để thêm tính năng. Các lần sau không cần tự tải/chạy bộ cài bằng tay. Windows cần thoát app trong lúc thay binary và mở lại sau khi cập nhật; đây không phải hot reload.

## Thiết lập GitHub một lần

1. Đưa source và workflow lên repo công khai `hieuknguyen/RouteLab`. Workflow hỗ trợ cả app ở root lẫn thư mục `rust-proxy-manager/`. GitHub chỉ chạy workflow trong `.github/workflows` ở root repo.
2. Khóa ký được tạo tại `H:\RouteLab\.release-keys\routelab.key`. Chỉ public key được nhúng trong `tauri.conf.json`; private key được gitignore. Sao lưu private key và giữ nguyên cho các phiên bản sau.
3. Lưu private key vào GitHub Actions repository secret **TAURI_SIGNING_PRIVATE_KEY**. Khóa hiện dùng password rỗng; có thể để **TAURI_SIGNING_PRIVATE_KEY_PASSWORD** chưa khai báo. Với khóa có password, đặt thêm secret này.

```powershell
Get-Content -LiteralPath 'H:\RouteLab\.release-keys\routelab.key' -Raw |
    gh secret set TAURI_SIGNING_PRIVATE_KEY --repo hieuknguyen/RouteLab
```

Không đưa private key hay token GitHub vào source, JSON hoặc app đã phân phối. App đọc các asset công khai, không cần GitHub token. Chỉ đổi public key khi đã có kế hoạch chuyển khóa cho các bản đang được cài.

## Phát hành phiên bản mới

1. Tăng cùng phiên bản trong `package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, entry `routelab` trong `Cargo.lock`, `src-tauri/tauri.conf.json` và dòng phiên bản ở giao diện.
2. Cập nhật `RELEASE_NOTES.md`, commit rồi push source.
3. Tạo/push tag khớp phiên bản:

```powershell
git tag v0.1.4
git push origin v0.1.4
```

Workflow **Release RouteLab Windows** kiểm tra phiên bản, build bằng private key từ GitHub Secrets, chạy test rồi phát hành ba asset: `RouteLab_0.1.4_x64-setup.exe`, `.exe.sig` tương ứng và `latest.json`. Bản phát hành ổn định được đặt làm Latest. Workflow từ chối ghi đè release đã tồn tại; sửa lỗi bằng phiên bản mới.

Nếu GitHub chưa có release/`latest.json` hoặc mất mạng, giao diện báo trạng thái và không dừng các proxy đang chạy.

## Build tại máy

Trong workspace ban đầu, `H:\RouteLab\build.ps1 -RunTests` tự nạp private key đã gitignore. Ở máy khác, cài Rust MSVC/Node/Build Tools và đặt `TAURI_SIGNING_PRIVATE_KEY` trước khi chạy `npm ci` và `npm run tauri -- build -- --locked`.

Build CI cho pull request dùng `.github/tauri-ci.json` để không tạo artifact updater có chữ ký. Không phân phối bản CI unsigned qua endpoint cập nhật.
