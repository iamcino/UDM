<div align="center">

<img src="crates/gui/assets/icon-256.png" width="96" alt="UDM">

# Universal Download Manager (UDM)

**Trình quản lý tải xuống gọn nhẹ cho Windows 11, đưa quyền kiểm soát về tay bạn.**<br>
Chia nhỏ tệp thành nhiều luồng tải song song, lưu tiến trình bền vững trên đĩa, không tài khoản, không đo lường từ xa.

**Tiếng Việt** · [English](README.en.md)

[![GitHub release](https://img.shields.io/github/v/release/iamcino/udm?label=GitHub&logo=github&color=0a7aff)](https://github.com/iamcino/udm/releases)
[![GitLab release](https://img.shields.io/gitlab/v/release/cino-group/udm?label=GitLab&logo=gitlab&color=fc6d26)](https://gitlab.com/cino-group/udm/-/releases)
[![CI](https://github.com/iamcino/udm/actions/workflows/ci.yml/badge.svg)](https://github.com/iamcino/udm/actions/workflows/ci.yml)
![Platform](https://img.shields.io/badge/platform-Windows%2011%20x64-0a7aff)
[![License: PolyForm Noncommercial 1.0.0](https://img.shields.io/badge/license-PolyForm%20Noncommercial%201.0.0-green)](LICENSE)

[Tải bản phát hành (GitHub)](https://github.com/iamcino/udm/releases/latest) · [Tải bản phát hành (GitLab)](https://gitlab.com/cino-group/udm/-/releases/permalink/latest/downloads/UDM-setup.exe) · [Nhật ký thay đổi](CHANGELOG.vi.md) · [Mục lục tài liệu](docs/README.md) · [Báo lỗi](https://github.com/iamcino/udm/issues)

</div>

## UDM là gì?

Universal Download Manager (UDM) là trình quản lý tải xuống mã nguồn mở viết bằng Rust và giao diện [Slint](https://slint.dev), dành riêng cho **Windows 11 x64**.

- **Tải nhiều luồng song song** qua HTTP/1.1, HTTP/2 và HTTP/3 (QUIC).
- **Tạm dừng và tiếp tục an toàn**: lưu tiến trình thành tệp `<tên-tệp>.udm.part` và chỉ dùng lại dữ liệu cũ khi máy chủ xác nhận đúng cùng tệp.
- **Kiểm tra toàn vẹn**: hỗ trợ xác minh mã băm SHA-256, SHA-512, SHA-1, MD5 và BLAKE3 trước khi hoàn tất.
- **Tiếp nhận từ trình duyệt**: tích hợp với nhóm trình duyệt Chromium và Gecko thông qua `UDM-host.exe` trên máy.
- **Riêng tư, xử lý cục bộ**: không có tài khoản, không quảng cáo, không gửi dữ liệu đo lường hay lịch sử tải xuống ra ngoài.

## Cài đặt

### 1. Ứng dụng máy tính (Windows 11 x64)

- **Bản cài đặt (`UDM-<phiên-bản>-setup.exe`)**: tải từ [GitHub Releases](https://github.com/iamcino/udm/releases/latest) hoặc [GitLab Releases](https://gitlab.com/cino-group/udm/-/releases/permalink/latest/downloads/UDM-setup.exe). Mặc định cài cho mọi người dùng vào `%PROGRAMFILES%\UDM` (hỏi quyền quản trị một lần khi cài/gỡ); chạy kèm `/PERUSER` để cài riêng cho tài khoản hiện tại vào `%LOCALAPPDATA%\Programs\UDM` mà không cần quyền quản trị.
- **Bản portable (`UDM-<phiên-bản>-portable.zip`)**: giải nén vào thư mục có quyền ghi và chạy `UDM.exe`. Dữ liệu ứng dụng nằm trong thư mục `data\` cạnh tệp thực thi.

> **Lưu ý SmartScreen:** Bản phát hành được ký bằng chứng chỉ tự phát hành của dự án, nên Windows có thể hiện cảnh báo "Windows protected your PC" ở lần chạy đầu. Chọn **More info > Run anyway** và đối chiếu chữ ký/SHA-256 theo mục [Xác minh bản phát hành](#xác-minh-bản-phát-hành-tự-ký).

### 2. Tiện ích trình duyệt

Cài tiện ích từ cửa hàng chính thức của trình duyệt. Nạp thủ công từ gói đính kèm chỉ dành cho nhà phát triển thử bản local.

- <img src="crates/gui/assets/links/chrome-web-store.svg" alt="Chrome Web Store" width="16" height="16"> [**Chrome Web Store**](https://chromewebstore.google.com/detail/alcngbbggbcbjkbhlmampinlcioihcmm) (Chromium - Chrome, Brave, Vivaldi, Opera): cài trực tiếp từ Chrome Web Store, hoặc giải nén `udm-extension-chrome-<phiên-bản>.zip` (hoặc dùng thư mục `extension\chrome`), mở `chrome://extensions`, bật **Developer mode**, bấm **Load unpacked** và chọn thư mục tiện ích.
- <img src="crates/gui/assets/links/edge-addons.svg" alt="Microsoft Edge Add-ons" width="16" height="16"> [**Microsoft Edge Add-ons**](https://microsoftedge.microsoft.com/addons/detail/icddgiofbkoggmmpbjobhhlgkklhdneh) (Microsoft Edge): cài trực tiếp từ Microsoft Edge Add-ons, hoặc dùng quy trình **Load unpacked** tương tự trên `edge://extensions`.
- <img src="crates/gui/assets/links/firefox-addons.svg" alt="Firefox Add-ons" width="16" height="16"> [**Firefox Add-ons**](https://addons.mozilla.org/en-US/firefox/addon/udm-integration/) (Firefox, Zen Browser, LibreWolf, Floorp, Waterfox): mở link này ngay trong trình duyệt Gecko của bạn và cài trực tiếp từ Firefox Add-ons. Bản trên store đã được ký, cài vĩnh viễn và tự cập nhật; đừng nạp thủ công tệp zip chưa ký đi kèm dưới dạng tiện ích tạm, vì trình duyệt sẽ báo unverified (chưa được xác minh) và bản nạp tạm sẽ mất khi khởi động lại trình duyệt; nạp tạm như vậy chỉ dành cho nhà phát triển thử bản local. Nếu bạn đã cài từ tệp và tiện ích bị báo unverified, mở `about:addons`, gỡ tiện ích đó (**Remove**) rồi cài lại từ Firefox Add-ons ở link trên.

## Tải thử lần đầu

1. Mở **UDM**, dán một liên kết HTTP hoặc HTTPS trực tiếp vào ô nhập ở thanh công cụ rồi nhấn **Enter** (hoặc bấm **Add**). Muốn nhập nhiều liên kết, chọn thư mục đích hoặc nhập mã checksum, bấm **Add Download**.
2. Theo dõi tiến độ, tốc độ, trạng thái và giao thức trong danh sách. Bấm chọn một dòng để xem chi tiết của lượt tải đó; nhấp đúp vào lượt tải đã xong để mở tệp. Dùng các nút trên dòng hoặc thanh công cụ để tạm dừng, tiếp tục, hủy hoặc mở tệp/thư mục.
3. Khi đóng cửa sổ chính (mặc định **Close window to the tray** đang bật), UDM thu nhỏ xuống khay hệ thống để tải tiếp:
   - **Bấm chuột trái** vào biểu tượng khay: mở và đưa cửa sổ chính lên trước.
   - **Bấm chuột phải** vào biểu tượng khay: bật hoặc tắt popup khay (bấm chuột phải lần nữa sẽ ẩn popup). Trong popup có các nút trên dòng (**Resume**/**Retry**, **Pause**, **Cancel**, **Open File**, **Open Folder**, **Copy URL**, **Copy Destination**), nút **Open UDM** (**Mở UDM**), **Hide** (**Ẩn**), **Update**, **Settings** và **Quit**.

## Tích hợp trình duyệt

1. Cài tiện ích trình duyệt ở bước trên.
2. Trong UDM, mở **Settings > BROWSER INTEGRATION**:
   - **Nhóm Chromium** (Chrome, Edge, Vivaldi, Opera, Brave): mở trang Options của tiện ích, sao chép Extension ID, dán vào dòng Chromium rồi bật công tắc.
   - **Nhóm Gecko** (Firefox, Zen Browser, LibreWolf, Floorp, Waterfox): dùng sẵn ID cố định `udm-integration@cino.pw`, chỉ cần bật công tắc (không cần nhập ID).
3. Công tắc đăng ký `UDM-host.exe` ngay lập tức ở cả phạm vi **per-user / portable** (ghi khóa HKCU) và **all-users** (hỏi quyền quản trị để ghi khóa HKLM). Khi dời thư mục portable, lần khởi động sau UDM tự sửa lại đường dẫn host.

## Tham quan Settings

Mở **Settings** (thanh bên trái hoặc biểu tượng bánh răng trong popup khay) để điều chỉnh:

- **Appearance**: chọn chế độ **Dark** / Light, bật **Follow Windows** để tự theo giao diện Windows, chọn màu nhấn và ngôn ngữ (tiếng Việt / English). Áp dụng ngay lập tức.
- **WINDOW**: **Close window to the tray**, **Minimize window to the tray**, **Start minimized in the tray**, **Start with Windows** (chỉ ghi một khóa trong `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`), và **Open file when a download completes**.
- **QUEUE**: **Parallel tasks** (số lượt tải chạy đồng thời) và **Connections per task** (số luồng mỗi lượt tải).
- **DESTINATION** & **CATEGORIES**: thư mục tải mặc định và tùy chọn **Sort downloads into category subfolders** cùng trình chỉnh sửa quy tắc đuôi tệp.
- **TRANSPORT**: chính sách **Auto - use Alt-Svc advertisements**, **Prefer HTTP/3**, **HTTP/3 only**, **Never HTTP/3**, bật/tắt **Enable QUIC / HTTP3** và **Use the system proxy for HTTP/1.1-2**.
- **INTEGRITY**: **Verify checksums before renaming .part files** và cách xử lý khi trùng tệp (**Rename to a unique name**, **Overwrite**, **Refuse to start**).
- **IDENTITY & LOGGING**: tùy chỉnh **User-Agent header** và **Local log level**.
- **UPDATES**: **Enable update checks** (kiểm tra lúc khởi động và mỗi 6 giờ), nút **Check for Updates** và **Apply Update**.
- **CLIPBOARD & DROP**: **Watch the clipboard for download URLs** (mặc định tắt; chỉ đọc văn bản để tìm URL HTTP/HTTPS) và nút **Open Drop Target**.
- **BROWSER INTEGRATION**: công tắc kết nối nhóm Chromium và Gecko, cùng các công tắc capture áp dụng ngay: bắt lượt tải, gửi cookie/header đăng nhập, và cho phép trình duyệt khởi động UDM thu nhỏ.
- **Lưu thay đổi**: các mục **WINDOW**, **QUEUE**, **DESTINATION**, **TRANSPORT**, **INTEGRITY** và **IDENTITY & LOGGING** chỉ áp dụng khi bấm **Save**; **Appearance**, **UPDATES**, **CLIPBOARD & DROP** và các công tắc **BROWSER INTEGRATION** áp dụng ngay.

## Ảnh chụp màn hình

Bộ ảnh chụp giao diện hiện có trong `docs/screenshots/` (được chụp từ bản 0.8.0, theme Cinder, ở cả hai chế độ Dark và Light):

| Giao diện Dark | Giao diện Light |
|---|---|
| ![Cửa sổ chính, giao diện Dark](docs/screenshots/main-dark.png) | ![Cửa sổ chính, giao diện Light](docs/screenshots/main-light.png) |
| ![Tiến độ tải, giao diện Dark](docs/screenshots/progress-dark.png) | ![Tiến độ tải, giao diện Light](docs/screenshots/progress-light.png) |
| ![Hộp thoại tải xuống, giao diện Dark](docs/screenshots/dialog-dark.png) | ![Hộp thoại tải xuống, giao diện Light](docs/screenshots/dialog-light.png) |
| ![Cài đặt, giao diện Dark](docs/screenshots/settings-dark.png) | ![Cài đặt, giao diện Light](docs/screenshots/settings-light.png) |
| ![Drop Target, giao diện Dark](docs/screenshots/drop-target-dark.png) | ![Drop Target, giao diện Light](docs/screenshots/drop-target-light.png) |
| ![Hộp thoại tải từ trình duyệt, giao diện Dark](docs/screenshots/browser-dialog-dark.png) | ![Hộp thoại tải từ trình duyệt, giao diện Light](docs/screenshots/browser-dialog-light.png) |
| ![Popup khay hệ thống, giao diện Dark](docs/screenshots/tray-dark.png) | ![Popup khay hệ thống, giao diện Light](docs/screenshots/tray-light.png) |

## Cập nhật và xác minh bản phát hành

### Cơ chế tự kiểm tra cập nhật

UDM kiểm tra tệp `version.json` trên cả **GitHub** và **GitLab** lúc khởi động và mỗi 6 giờ (khi **Enable update checks** đang bật), rồi lấy phiên bản mới nhất đạt chuẩn trong hai nguồn. Người dùng luôn chủ động bấm **Apply Update** (hoặc nút **Update** sáng lên trong popup khay khi có bản mới):

- Tải gói portable `.zip` và tệp `.sha256` đi kèm.
- Đối chiếu mã SHA-256 trước khi giải nén.
- Xác minh chữ ký **Authenticode** (`WinVerifyTrust`), mã khóa công khai (SPKI pin) và dấu thời gian RFC 3161 trên mọi tệp thực thi trước khi thay thế.

### Xác minh bản phát hành tự ký

- **Chứng chỉ ký mã**: đối chiếu PowerShell `(Get-AuthenticodeSignature .\UDM.exe).SignerCertificate.Thumbprint` phải khớp `9FEE47A048EB37ABD97751E89DD750F75A38C5D4` (chứng chỉ tại [docs/signing/UDM-codesign.cer](docs/signing/UDM-codesign.cer)).
- **Danh sách mã băm có chữ ký Sigstore**: kiểm tra `SHA256SUMS.txt` bằng `cosign verify-blob` với tệp `SHA256SUMS.txt.sigstore.json` đính kèm mỗi bản phát hành.
- **Báo cáo quét VirusTotal**: mỗi bản phát hành đính kèm tệp `virustotal-<tag>.json` (ví dụ `virustotal-v0.6.1.json`) chứa kết quả và liên kết quét VirusTotal của bộ cài.

## Quyền riêng tư

Mọi hoạt động quản lý hàng đợi, lưu lịch sử (`udm.redb`), nhật ký (`logs\udm.log`) và chuyển giao từ trình duyệt qua Native Messaging (`UDM-host.exe`) diễn ra hoàn toàn cục bộ trên máy Windows của bạn. UDM không thu thập dữ liệu phân tích, không quảng cáo và không gửi báo cáo sự cố từ xa.

- Chính sách quyền riêng tư của ứng dụng máy tính: [docs/PRIVACY.md](docs/PRIVACY.md).
- Chính sách quyền riêng tư của tiện ích trình duyệt (phù hợp chuẩn nộp cửa hàng): [docs/store/PRIVACY.vi.md](docs/store/PRIVACY.vi.md) · [English](docs/store/PRIVACY.en.md).

## Hỏi đáp và khắc phục sự cố

- **Một số trang web báo lỗi tải xuống dù trình duyệt tải bình thường?**
  Phiên bản 0.6.2 khắc phục hai nguyên nhân hay gặp: (1) khi đã có tệp tạm `.udm.part` của lượt tải khác cùng tên trong thư mục đích, UDM nhận diện đường dẫn đang bị chiếm để không ghi đè chéo dữ liệu tạm; (2) khi trình duyệt chuyển giao lượt tải, tiện ích chuyển tiếp địa chỉ trang giới thiệu (`Referer`) nếu trình duyệt cung cấp để máy chủ không từ chối yêu cầu thăm dò và tải phân đoạn. Từ bản 0.7.0, cookie và tiêu đề `Authorization` được chuyển khi công tắc context đang bật; nếu tắt, liên kết cần phiên đăng nhập riêng vẫn có thể phải tải trực tiếp trong trình duyệt.
- **Mạng công ty bắt buộc dùng HTTP proxy và lượt tải không chạy?**
  Vào **Settings > TRANSPORT**, bật **Use the system proxy for HTTP/1.1-2** và đặt chính sách thành **Never HTTP/3** (vì QUIC chạy qua UDP nên không đi qua HTTP proxy hệ thống).
- **Zen Browser không kết nối được tiện ích?**
  Zen Browser 1.21.15b trở lên có lỗi hồi quy Native Messaging ở phía Zen (Zen issue #15432) khiến bước ghép nối có thể thất bại dù UDM đã đăng ký đúng; đây là lỗi của Zen, không phải lỗi đăng ký của UDM. Khi phát hiện trường hợp này, UDM hiển thị thông báo ngay trong **Settings > BROWSER INTEGRATION**.
- **Chạy `UDM-cli` báo không mở được cơ sở dữ liệu?**
  Ứng dụng giao diện và `UDM-cli` không mở cùng lúc một tệp `udm.redb`. Hãy thoát UDM bằng nút **Quit** trong popup khay rồi mới chạy CLI.
- **Xem thêm**: [Hướng dẫn vận hành và xử lý sự cố](docs/OPERATIONS.md) · [Tài liệu tiện ích trình duyệt](extension/README.md).

Từ phiên bản 0.7.0, tiện ích có thể gửi thông tin yêu cầu tải đến UDM trên máy. Xem [chính sách quyền riêng tư của tiện ích](docs/store/PRIVACY.vi.md).

---

## Dành cho nhà phát triển

### Biên dịch và kiểm thử

Công cụ yêu cầu: Rust **1.99.1** (được ghim trong `rust-toolchain.toml`, MSRV 1.92), bộ build MSVC trên Windows (hoặc MinGW-w64 khi cross-compile từ Linux), NSIS 3 nếu đóng gói bộ cài, và Node.js cho kiểm thử tiện ích.

```powershell
# Biên dịch ứng dụng, CLI và native host
cargo build --release --locked -p udm-gui -p udm-cli -p udm-host

# Đóng gói bản Windows (dùng mã Slint đã sinh sẵn nếu không compile Slint)
python .\packaging\windows\build.py -NoSlintCompile

# Bộ kiểm thử chuẩn của repo
cargo test -p usagi --locked
cargo test --workspace --locked --no-default-features
cargo check --workspace --all-targets --locked --no-default-features
cargo check -p udm-gui --locked --features slint-compile
node extension/tests/handoff.test.js
```

Xem chi tiết tại [Hướng dẫn biên dịch](docs/BUILD.md).

### Kiến trúc và tài liệu kỹ thuật

```text
Browser extension -- Native Messaging --> UDM-host.exe
                                               | per-user named pipe
                                               v
UDM.exe (Slint UI, tray) --------------> Usagi engine <--- UDM-cli.exe
                                               |
                           +-------------------+-------------------+
                           v                   v                   v
                    HTTP/3 · HTTP/2        udm.redb         .udm.part -> final
                    · HTTP/1.1
```

- `crates/core` (usagi): lõi tải xuống đa luồng, giao thức HTTP/1.1-2-3, bộ nhớ bền vững redb, bộ cập nhật và điều phối tích hợp trình duyệt.
- `crates/gui` (udm-gui / UDM.exe): giao diện Slint, khay hệ thống, hộp thoại thêm tải và cài đặt.
- `crates/host` (udm-host / UDM-host.exe): chương trình Native Messaging chuyển tiếp yêu cầu giữa trình duyệt và UDM.exe, kèm đăng ký HKCU/HKLM.
- `crates/cli` (udm-cli / UDM-cli.exe): giao diện dòng lệnh dùng chung lõi usagi.
- `extension/`: tiện ích trình duyệt cho Chromium và Gecko.

Tài liệu chi tiết: [Mục lục tài liệu](docs/README.md) · [Kiến trúc](docs/ARCHITECTURE.md) · [Thiết kế giao diện](docs/DESIGN.md) · [Lõi Usagi](docs/ENGINE.md) · [Tham chiếu](docs/REFERENCES.md).

### Đóng góp

Repo phát hành theo PolyForm Noncommercial License 1.0.0 ([LICENSE](LICENSE)). Trước khi gửi thay đổi, hãy chạy `cargo test` và `python tools/junk-guard.py` để bảo đảm không lọt tệp nháp vào lịch sử git.
