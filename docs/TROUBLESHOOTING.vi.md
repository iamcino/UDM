# Khắc phục sự cố

[English](TROUBLESHOOTING.md) · **Tiếng Việt** · [Mục lục](README.md)

## Tải tệp

| Bạn thấy | Thử |
|---|---|
| Lượt tải báo lỗi vì liên kết hết hạn | Lấy liên kết mới rồi chọn [Thay đường dẫn](DOWNLOADS.vi.md#liên-kết-hết-hạn). |
| Trình duyệt tải được, UDM thì không | Trang có thể cần đăng nhập. Bật **Gửi cookie đăng nhập cho UDM** trong **Cài đặt > Trình duyệt** rồi bấm tải lại từ trang web. |
| Tải lại từ đầu thay vì tải tiếp | Máy chủ không hỗ trợ tải tiếp, hoặc tệp trên máy chủ đã đổi. |
| Đã 100% nhưng chưa xong | UDM đang ghi nốt và kiểm tra tệp. Tệp lớn cần thêm một lúc. |
| Chậm hơn mong đợi | Kiểm tra **Giới hạn tốc độ**. Thử giảm số kết nối nếu máy chủ giới hạn. |
| Mạng công ty bắt dùng proxy | Để **Proxy** là **Theo Windows** trong **Cài đặt > Kết nối**, hoặc ghi proxy riêng ở đó, và không chọn **Chỉ HTTP/3**. |
| Hàng đợi không chạy đúng giờ | UDM phải đang mở và máy không ngủ. Xem [Hàng đợi](QUEUES.vi.md#cần-biết). |

## Trình duyệt

| Bạn thấy | Thử |
|---|---|
| Bấm tải nhưng UDM không nhận | Mở UDM, xem dòng trình duyệt trong **Cài đặt > Trình duyệt** đã bật chưa. Báo đăng ký lỗi thì tắt rồi bật lại. |
| Chrome hỏi nơi lưu trước khi UDM hiện | Tắt "Ask where to save each file before downloading" trong cài đặt tải xuống của Chrome. |
| Vừa dời thư mục bản portable | Mở UDM một lần để UDM tự sửa đường dẫn. |
| Tiện ích Firefox báo chưa được xác minh | Bản đó cài từ tệp. Gỡ trong `about:addons` rồi cài lại từ Firefox Add-ons. |
| Zen không kết nối được | Zen 1.21.15b trở lên có lỗi ở phía Zen. UDM báo điều này trong **Cài đặt > Trình duyệt**. |
| Dòng **Cần khôi phục** trong danh sách | Lượt bàn giao bị ngắt giữa chừng. Kiểm tra xem tệp đã có trong danh sách chưa trước khi tải lại. |

## Ứng dụng

| Bạn thấy | Thử |
|---|---|
| Đóng cửa sổ mà UDM vẫn chạy | UDM thu vào khay để tải tiếp. Bấm chuột phải vào biểu tượng ở khay, chọn **Thoát hẳn**. |
| `UDM-cli` báo không mở được cơ sở dữ liệu | Chỉ một chương trình dùng được dữ liệu cùng lúc. Thoát hẳn UDM trước. |
| Quay về bản cũ thì không mở được | Bản cũ có thể không đọc được dữ liệu của bản mới. Nên sao lưu trước khi đổi bản. |

## Báo lỗi

Mở **Giới thiệu > Mở nhật ký**, rồi tạo [báo lỗi trên GitHub](https://github.com/iamcino/udm/issues) với phiên bản UDM, việc bạn đang làm và đoạn nhật ký liên quan. Nhật ký có thể chứa liên kết và tên tệp, hãy xoá phần riêng tư trước khi gửi.
