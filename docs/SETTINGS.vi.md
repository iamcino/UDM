# Cài đặt trong ứng dụng

[English](SETTINGS.md) · **Tiếng Việt** · [Mục lục](README.md)

Cài đặt tự lưu ngay khi bạn thay đổi, không có nút Lưu. Tất cả chỉ nằm trên máy này.

<picture><source media="(prefers-color-scheme: dark)" srcset="screenshots/settings-dark-vi.png"><img src="screenshots/settings-light-vi.png" width="760" alt="Trang Cài đặt"></picture>

## Chung

| Cài đặt | Mặc định | Ghi chú |
|---|---|---|
| Chủ đề | Than | Mỗi chủ đề được vẽ bằng đúng chất liệu của nó. Than cháy theo màu nhấn của bạn, các chủ đề khác có màu riêng. |
| Chế độ màu, Màu nhấn, Ngôn ngữ | | Chọn **Tự động** thì theo Windows. Bản cài mới dùng màu nhấn cam. |
| Âm thanh | Thông báo | Tiếng của chủ đề khi cửa sổ UDM đang ở phía trước; nếu không, Windows phát tiếng của nó. **Cả khi bấm** thêm tiếng nhẹ cho nút. |
| Khởi động cùng Windows | Tắt | Không cần quyền quản trị. Nên để UDM ở thư mục cố định. |
| Mở ẩn trong khay hệ thống | Tắt | |
| Khi đóng cửa sổ | Thu vào khay | UDM vẫn tải tiếp. Chọn thoát hẳn nếu muốn. |
| Thu nhỏ cũng vào khay | Tắt | |
| Tiết kiệm bộ nhớ | Tắt | UDM vẽ không dùng card đồ họa nên cần ít bộ nhớ hơn nhiều. Chuyển động kém mượt hơn và theme Kính không trong. Áp dụng từ lần mở sau. Máy không có card đồ họa thì UDM đã làm vậy sẵn nên không hiện mục này. |
| Hiện thông báo của Windows | Bật | Khi tải xong hoặc lỗi hẳn. Bấm vào thông báo để mở tệp hoặc thư mục. |
| Tự mở tệp | Tắt | Khi tải xong. |
| Tự giải nén | Tắt | ZIP, 7z, RAR và TAR, vào thư mục cạnh tệp nén. Tệp nén vẫn còn. Xem bên dưới. |
| Khi tải xong tất cả | Không làm gì | Cho máy ngủ hoặc tắt máy. Có 60 giây để hủy. Chỉ dùng cho lần này, mở lại UDM là về mặc định. |
| Không để máy ngủ khi đang tải | Bật | Màn hình vẫn có thể tắt. |

Ở khay: bấm chuột trái để mở cửa sổ, chuột phải để xem các lượt đang tải và thoát hẳn.

### Tự giải nén

UDM đọc tệp nén bằng thư viện có sẵn của Windows, nên mở được loại nào là tùy bản Windows: ZIP và TAR thì máy nào cũng được, các loại khác cần Windows 11 mới và có thể không mở được trên Windows 10.

- Không bao giờ ghi đè tệp có sẵn. Nếu trùng tên, thư mục mới có thêm số.
- Tệp nén có mật khẩu, chia nhiều phần, hoặc muốn ghi ra ngoài thư mục của nó thì để nguyên, và UDM báo lý do.
- Windows vẫn coi các tệp bên trong là tải từ Internet, giống như tệp nén.
- Nếu bật **Tự mở tệp**, UDM mở thư mục vừa giải nén thay cho tệp nén. **Khi tải xong tất cả** sẽ chờ giải nén xong.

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
| Giới hạn khác theo giờ | Tắt | Thay cho giới hạn trên trong khoảng giờ bạn đặt, mỗi ngày. |
| Tự thử lại khi lỗi | Bật | Khi mất mạng, UDM chờ có mạng lại, tối đa 12 giờ. |
| Tải tiếp khi mở lại UDM | Tắt | Cho các lượt đang tải lúc UDM đóng. Khi tắt, UDM sẽ hỏi trước. |

## Danh mục

Mỗi danh mục gom một nhóm đuôi tệp vào một thư mục con. Thay đổi áp dụng cho lượt tải mới, tệp đã tải không bị chuyển chỗ.

## Kết nối

| Cài đặt | Mặc định | Ghi chú |
|---|---|---|
| HTTP/3 | Tự động | Dùng khi máy chủ có hỗ trợ. |
| Proxy | Theo Windows | Địa chỉ đi qua proxy thì không dùng HTTP/3. Chọn **Proxy riêng** để ghi địa chỉ HTTP hoặc SOCKS5 và đăng nhập. Mạng nội bộ vẫn đi thẳng. UDM tự kiểm tra bản mới thì vẫn theo Windows. |
| Trang web | Trống | Thư mục, số kết nối và đăng nhập cho từng trang, xem bên dưới. |
| User-Agent | `udm/<phiên bản>` | Tên UDM gửi cho máy chủ. |

### Từng trang web

Bấm **Thêm trang web** và ghi địa chỉ, ví dụ `example.com` hoặc `nas.local:5001`. Để trống phần nào thì phần đó như thường.

- **Thư mục và số kết nối** cũng áp dụng cho tên miền con, như `dl.example.com`. Thư mục bạn tự chọn khi tải vẫn được ưu tiên.
- **Đăng nhập** chỉ gửi đến đúng địa chỉ đã ghi, theo kiểu Basic mà NAS và máy chủ công ty hay dùng. Nếu địa chỉ bắt đầu bằng `http://`, mật khẩu đi qua mạng mà không được mã hoá.
- **Mật khẩu** được Windows mã hoá cho tài khoản của bạn. Chép UDM sang máy khác thì phải nhập lại.

## Trình duyệt, Bảng tạm

- **Trình duyệt**: xem [Trình duyệt và media](BROWSER.vi.md).
- **Theo dõi bảng tạm** (mặc định tắt): khi bạn sao chép liên kết, UDM mở cửa sổ thêm lượt tải. UDM chỉ tìm liên kết HTTP và HTTPS, không tải gì trước khi bạn bấm.
- **Ô thả đường dẫn**: một cửa sổ nhỏ để kéo liên kết vào.

## Cập nhật và dữ liệu

Tự kiểm tra bản mới lúc khởi động và mỗi 6 giờ (mặc định bật), cài khi bạn bấm. **Khôi phục mặc định** đưa mọi cài đặt về ban đầu.
