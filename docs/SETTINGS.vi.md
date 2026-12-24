# Cài đặt trong ứng dụng

[English](SETTINGS.md) · **Tiếng Việt** · [Mục lục](README.md)

Cài đặt tự lưu ngay khi bạn thay đổi, không có nút Lưu. Tất cả chỉ nằm trên máy này.

<picture><source media="(prefers-color-scheme: dark)" srcset="screenshots/settings-dark-vi.png"><img src="screenshots/settings-light-vi.png" width="760" alt="Trang Cài đặt"></picture>

## Chung

| Cài đặt | Mặc định | Ghi chú |
|---|---|---|
| Chế độ màu, Màu nhấn, Ngôn ngữ | | Chọn **Tự động** thì theo Windows. |
| Khởi động cùng Windows | Tắt | Không cần quyền quản trị. Nên để UDM ở thư mục cố định. |
| Mở ẩn trong khay hệ thống | Tắt | |
| Khi đóng cửa sổ | Thu vào khay | UDM vẫn tải tiếp. Chọn thoát hẳn nếu muốn. |
| Thu nhỏ cũng vào khay | Tắt | |
| Hiện thông báo của Windows | Bật | Khi tải xong hoặc lỗi hẳn. Bấm vào thông báo để mở tệp hoặc thư mục. |
| Tự mở tệp | Tắt | Khi tải xong. |
| Khi tải xong tất cả | Không làm gì | Cho máy ngủ hoặc tắt máy. Có 60 giây để hủy. Chỉ dùng cho lần này, mở lại UDM là về mặc định. |
| Không để máy ngủ khi đang tải | Bật | Màn hình vẫn có thể tắt. |

Ở khay: bấm chuột trái để mở cửa sổ, chuột phải để xem các lượt đang tải và thoát hẳn.

## Tải xuống

| Cài đặt | Mặc định | Ghi chú |
|---|---|---|
| Thư mục mặc định | Thư mục Tải xuống của Windows | |
| Chia vào thư mục con theo danh mục | Tắt | Ví dụ `Downloads\Documents`. |
| Khi tệp đã tồn tại | Đặt tên mới | Có thể chọn ghi đè hoặc không tải. |
| Đối chiếu mã kiểm tra trước khi hoàn tất | Bật | Khi liên kết hoặc bạn có đưa mã. |
| Số lượt tải cùng lúc | 3 | |
| Số kết nối mỗi lượt tải | 8 | Nhiều hơn thường nhanh hơn, nhưng có máy chủ giới hạn. |
| Giới hạn tốc độ | Không | Tính chung cho mọi lượt tải. |
| Tự thử lại khi lỗi | Bật | Tối đa 3 lần, cách nhau 30 giây, khi lỗi mạng. |

## Danh mục

Mỗi danh mục gom một nhóm đuôi tệp vào một thư mục con. Thay đổi áp dụng cho lượt tải mới, tệp đã tải không bị chuyển chỗ.

## Kết nối

| Cài đặt | Mặc định | Ghi chú |
|---|---|---|
| HTTP/3 | Tự động | Dùng khi máy chủ có hỗ trợ. |
| Dùng proxy của hệ thống | Bật | Địa chỉ đi qua proxy thì không dùng HTTP/3. |
| User-Agent | `udm/<phiên bản>` | Tên UDM gửi cho máy chủ. |

## Trình duyệt, Bảng tạm

- **Trình duyệt**: xem [Trình duyệt và media](BROWSER.vi.md).
- **Theo dõi bảng tạm** (mặc định tắt): khi bạn sao chép liên kết, UDM mở cửa sổ thêm lượt tải. UDM chỉ tìm liên kết HTTP và HTTPS, không tải gì trước khi bạn bấm.
- **Ô thả đường dẫn**: một cửa sổ nhỏ để kéo liên kết vào.

## Cập nhật và dữ liệu

Tự kiểm tra bản mới lúc khởi động và mỗi 6 giờ (mặc định bật), cài khi bạn bấm. **Khôi phục mặc định** đưa mọi cài đặt về ban đầu.
