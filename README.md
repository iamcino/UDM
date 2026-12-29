<div align="center">

<img src="crates/gui/assets/icon-256.png" width="88" alt="UDM">

# Universal Download Manager

**Trình quản lý tải xuống cho Windows 11. Nhanh, tiếp tục được sau khi ngắt, không tài khoản, không thu thập dữ liệu.**

**Tiếng Việt** · [English](README.en.md)

[![Bản mới nhất](https://img.shields.io/github/v/release/iamcino/udm?label=b%E1%BA%A3n%20m%E1%BB%9Bi%20nh%E1%BA%A5t&color=0a7aff)](https://github.com/iamcino/udm/releases/latest)
[![CI](https://github.com/iamcino/udm/actions/workflows/ci.yml/badge.svg)](https://github.com/iamcino/udm/actions/workflows/ci.yml)
![Windows 11 x64](https://img.shields.io/badge/Windows%2011-x64-0a7aff)
[![PolyForm Noncommercial 1.0.0](https://img.shields.io/badge/gi%E1%BA%A5y%20ph%C3%A9p-PolyForm%20Noncommercial-green)](LICENSE)

[**Tải UDM**](https://github.com/iamcino/udm/releases/latest) · [Tài liệu](docs/README.md) · [Có gì mới](CHANGELOG.vi.md) · [Báo lỗi](https://github.com/iamcino/udm/issues)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/main-dark-vi.png">
  <img src="docs/screenshots/main-light-vi.png" width="820" alt="Cửa sổ chính của UDM">
</picture>

</div>

## UDM làm được gì

- **Tải nhanh**: chia tệp thành nhiều kết nối, dùng HTTP/3, HTTP/2 hoặc HTTP/1.1 tuỳ máy chủ.
- **Tải tiếp**: tạm dừng, tắt máy hay mất mạng đều tiếp tục được khi máy chủ cho phép. Liên kết hết hạn thì thay liên kết mới rồi tải tiếp.
- **Nhận từ trình duyệt**: bấm tải trong Chrome, Edge, Firefox và các trình duyệt cùng họ, UDM nhận việc.
- **Tải media**: lưu luồng HLS và DASH thành một tệp, chọn được chất lượng. Không tải nội dung phát trực tiếp, nội dung có DRM và YouTube.
- **Hàng đợi và hẹn giờ**: gom tệp lớn lại, để tối tự tải.
- **Riêng tư**: lịch sử và cài đặt chỉ nằm trên máy bạn.

<table>
<tr>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/queues-dark-vi.png"><img src="docs/screenshots/queues-light-vi.png" alt="Trang Hàng đợi"></picture><br><b>Hàng đợi</b>: xếp thứ tự, đặt giờ chạy và giờ dừng</td>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/settings-dark-vi.png"><img src="docs/screenshots/settings-light-vi.png" alt="Trang Cài đặt"></picture><br><b>Cài đặt</b>: chủ đề, sáng tối, ngôn ngữ</td>
</tr>
<tr>
<td><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/dialog-dark-vi.png"><img src="docs/screenshots/dialog-light-vi.png" alt="Cửa sổ Thêm lượt tải"></picture><br><b>Thêm lượt tải</b>: xem dung lượng trước khi tải</td>
<td><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/details-dark-vi.png"><img src="docs/screenshots/details-light-vi.png" alt="Cửa sổ Chi tiết lượt tải"></picture><br><b>Chi tiết</b>: tốc độ, thời gian còn lại, nơi lưu</td>
</tr>
</table>

## Giao diện theo chất liệu

Mỗi tệp đang tải là một dải trong phong cảnh, dày theo tốc độ thật. Chủ đề quyết định dải đó làm bằng gì và phản ứng ra sao khi bạn chạm vào.

<table>
<tr>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/theme-porcelain-dark-vi.png"><img src="docs/screenshots/theme-porcelain-light-vi.png" alt="Sứ"></picture><br><b>Sứ</b></td>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/theme-glass-dark-vi.png"><img src="docs/screenshots/theme-glass-light-vi.png" alt="Kính"></picture><br><b>Kính</b></td>
</tr>
<tr>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/theme-paper-dark-vi.png"><img src="docs/screenshots/theme-paper-light-vi.png" alt="Giấy"></picture><br><b>Giấy</b></td>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/theme-ink-dark-vi.png"><img src="docs/screenshots/theme-ink-light-vi.png" alt="Mực"></picture><br><b>Mực</b></td>
</tr>
<tr>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/theme-christmas-dark-vi.png"><img src="docs/screenshots/theme-christmas-light-vi.png" alt="Noel"></picture><br><b>Noel</b></td>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/theme-tet-dark-vi.png"><img src="docs/screenshots/theme-tet-light-vi.png" alt="Tết"></picture><br><b>Tết</b></td>
</tr>
</table>

## Classic

Dành cho ai thích cửa sổ quen thuộc: loại tệp bên trái, danh sách ở giữa, tệp đang chọn bên phải.

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/theme-classic-dark-vi.png"><img src="docs/screenshots/theme-classic-light-vi.png" alt="Classic"></picture>

## Bắt đầu

1. Tải `UDM-<phiên bản>-setup.exe` từ [GitHub](https://github.com/iamcino/udm/releases/latest) hoặc [GitLab](https://gitlab.com/cino-group/udm/-/releases/permalink/latest/downloads/UDM-setup.exe) rồi chạy. Không muốn cài thì lấy bản `portable.zip`.
2. Nếu Windows hiện "Windows protected your PC", chọn **More info**, rồi **Run anyway**. Bản phát hành dùng chứng chỉ của riêng dự án, [cách kiểm tra ở đây](docs/INSTALL.vi.md#kiểm-tra-tệp-đã-tải).
3. Mở UDM, dán liên kết vào ô phía trên và nhấn **Enter**.

Để tải thẳng từ trình duyệt, cài tiện ích rồi bật trình duyệt đó trong **Cài đặt > Trình duyệt**:

| Trình duyệt | Cài từ |
|---|---|
| Chrome, Brave, Vivaldi, Opera | <img src="crates/gui/assets/links/chrome-web-store.svg" alt="Chrome Web Store" width="16" height="16"> [Chrome Web Store](https://chromewebstore.google.com/detail/alcngbbggbcbjkbhlmampinlcioihcmm) |
| Microsoft Edge | <img src="crates/gui/assets/links/edge-addons.svg" alt="Microsoft Edge Add-ons" width="16" height="16"> [Microsoft Edge Add-ons](https://microsoftedge.microsoft.com/addons/detail/icddgiofbkoggmmpbjobhhlgkklhdneh) |
| Firefox, Zen, LibreWolf, Floorp, Waterfox | <img src="crates/gui/assets/links/firefox-addons.svg" alt="Firefox Add-ons" width="16" height="16"> [Firefox Add-ons](https://addons.mozilla.org/en-US/firefox/addon/udm-integration/) |

## Tài liệu

| Bạn muốn | Đọc |
|---|---|
| Cài, cập nhật, kiểm tra tệp, gỡ | [Cài đặt](docs/INSTALL.vi.md) |
| Thêm lượt tải, tải hàng loạt, thay liên kết | [Tải tệp](docs/DOWNLOADS.vi.md) |
| Tải vào ban đêm | [Hàng đợi và hẹn giờ](docs/QUEUES.vi.md) |
| Tải từ trình duyệt, tải media trên trang | [Trình duyệt và media](docs/BROWSER.vi.md) |
| Biết mỗi cài đặt làm gì | [Cài đặt trong ứng dụng](docs/SETTINGS.vi.md) |
| Sửa khi có lỗi | [Khắc phục sự cố](docs/TROUBLESHOOTING.vi.md) |
| Biết UDM lưu và gửi gì | [Quyền riêng tư](docs/PRIVACY.md) (tiếng Anh) · [Tiện ích](docs/store/PRIVACY.vi.md) |
| Tự biên dịch hoặc sửa mã | [Biên dịch](docs/BUILD.md) · [Kiến trúc](docs/ARCHITECTURE.md) (tiếng Anh) |

## Giấy phép

[PolyForm Noncommercial 1.0.0](LICENSE): miễn phí cho mục đích phi thương mại. UDM viết bằng Rust và [Slint](https://slint.dev), giao diện dùng [Cino UI](https://github.com/iamcino/cino-ui).
