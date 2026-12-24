# Trình duyệt và media

[English](BROWSER.md) · **Tiếng Việt** · [Mục lục](README.md)

## Kết nối trình duyệt

1. Cài tiện ích từ cửa hàng của trình duyệt: [Chrome Web Store](https://chromewebstore.google.com/detail/alcngbbggbcbjkbhlmampinlcioihcmm) cho Chrome, Brave, Vivaldi, Opera; [Edge Add-ons](https://microsoftedge.microsoft.com/addons/detail/icddgiofbkoggmmpbjobhhlgkklhdneh) cho Edge; [Firefox Add-ons](https://addons.mozilla.org/en-US/firefox/addon/udm-integration/) cho Firefox, Zen, LibreWolf, Floorp, Waterfox.
2. Trong UDM, mở **Cài đặt > Trình duyệt** và bật dòng của trình duyệt đó. Không cần khởi động lại.
3. Tải thử một tệp. UDM hiện cửa sổ để bạn chọn nơi lưu.

**Mã tiện ích** để trống khi cài từ cửa hàng. Chỉ người tự nạp thư mục `extension` mới cần điền.

UDM không chạy thì trình duyệt tự tải như thường.

## Chọn cái gì được chuyển sang UDM

- Trong UDM, **Cài đặt > Trình duyệt**: bật tắt việc nhận lượt tải, hỏi trước khi tải, gửi cookie đăng nhập, và cho phép trình duyệt mở UDM khi cần.
- Trong **Tùy chọn** của tiện ích, mục **Không chuyển sang UDM với**: thêm tên miền (`example.com`), mọi tên miền con (`*.example.com`), đuôi tệp (`.iso`) hoặc đoạn chữ có trong liên kết.
- Bấm chuột phải vào liên kết, ảnh hoặc trang rồi chọn **Tải bằng UDM** để chuyển riêng mục đó.

Cửa sổ ẩn danh không bao giờ được chuyển sang UDM.

## Tải media trên trang

Khi trang phát video hoặc âm thanh, tiện ích tìm tệp và luồng HLS, DASH mà trình phát đang dùng.

1. Đưa chuột lên video và bấm nút tải ở góc, hoặc mở cửa sổ tiện ích và chọn trong **Media trên trang này**.
2. Chọn chất lượng, chỉ âm thanh hoặc phụ đề trong cửa sổ UDM.
3. Xem tiếp bình thường. Tiện ích không dừng video và không tự gửi yêu cầu nào.

Bạn cũng có thể dán thẳng liên kết `.m3u8` hoặc `.mpd` vào UDM. Video được lưu thành MP4 (luồng WebM giữ nguyên WebM), âm thanh thành M4A, phụ đề thành VTT hoặc SRT.

| Không tải | Vì sao |
|---|---|
| Nội dung đang phát trực tiếp | Chưa có tệp hoàn chỉnh. Thử lại khi có bản xem lại. |
| Nội dung có DRM hoặc mã hoá | UDM không gỡ bảo vệ. |
| YouTube | Không hỗ trợ. |

Không muốn thấy nút thì bấm dấu × trên nút để tắt cho trang đó, hoặc tắt hẳn **Hiện nút tải trên video** trong Tùy chọn. Danh sách trong cửa sổ tiện ích vẫn dùng được.

## Tải nhiều liên kết cùng lúc

1. Mở cửa sổ tiện ích và chọn **Liên kết trên trang này**, hoặc bấm chuột phải vào trang rồi chọn **Chọn liên kết trên trang này**.
2. Lọc theo loại tệp hoặc theo tên, chọn các dòng cần tải. Giữ Shift để chọn cả đoạn.
3. Bấm **Tải bằng UDM**. Các liên kết hiện ở trang Thêm của UDM để bạn chọn thư mục rồi bắt đầu.

Cách này không gửi cookie. Với tệp cần đăng nhập, hãy bấm tải ngay trên trang.

## Dữ liệu được gửi

Tiện ích chỉ gửi cho UDM trên chính máy bạn: liên kết, trang giới thiệu, tên trình duyệt, tên và dung lượng tệp. Khi **Gửi cookie đăng nhập cho UDM** đang bật (mặc định bật), tiện ích gửi thêm cookie và thông tin đăng nhập của yêu cầu đó, để tải được tệp cần đăng nhập. UDM lưu chúng dưới dạng mã hoá. Tắt đi thì các tệp đó có thể không tải được.

Chi tiết: [Quyền riêng tư của tiện ích](store/PRIVACY.vi.md). Cách hai bên bàn giao lượt tải: [tài liệu kỹ thuật](../extension/README.md) (tiếng Anh).
