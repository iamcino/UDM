# Tải tệp

[English](DOWNLOADS.md) · **Tiếng Việt** · [Mục lục](README.md)

## Tải một tệp

Dán liên kết vào ô phía trên cửa sổ chính rồi nhấn **Enter**.

Muốn chọn tên, thư mục, danh mục hoặc số kết nối thì để trống ô đó và bấm **Thêm**. UDM hỏi máy chủ tên và dung lượng trước, chưa tải gì cho đến khi bạn bấm nút tải.

## Tải nhiều tệp

| Bạn có | Cách làm |
|---|---|
| Vài liên kết | Bấm **Thêm**, dán mỗi dòng một liên kết. |
| Các tệp đánh số, như `anh-01.jpg` đến `anh-50.jpg` | Bấm **Hàng loạt**, viết `anh-*.jpg` rồi nhập khoảng số. |
| Một tệp văn bản chứa liên kết | Mở **Thao tác khác** cạnh danh sách, chọn **Nhập danh sách**. |
| Liên kết hay sao chép | Bật **Theo dõi bảng tạm** trong **Cài đặt > Bảng tạm**, hoặc kéo liên kết vào **Ô thả đường dẫn**. |

## Tạm dừng và tải tiếp

Phần đã tải nằm trong tệp `<tên>.udm.part` ở thư mục tải xuống. UDM chỉ tải tiếp khi máy chủ cho biết đó vẫn đúng là tệp cũ. Nếu máy chủ không hỗ trợ, UDM tải lại từ đầu.

Mất mạng thì UDM chờ và tự tải tiếp khi có mạng lại, tối đa 12 giờ. Liên kết chưa từng tải được gì thì UDM dừng sau vài phút. Đầy đĩa thì bạn chỉ cần dọn chỗ trống, lượt tải tự chạy tiếp.

Nếu UDM đóng hoặc máy khởi động lại khi đang tải, lần mở sau UDM sẽ hỏi có tải tiếp không. Muốn tải tiếp luôn, bật **Tải tiếp khi mở lại UDM** trong **Cài đặt > Tải xuống**.

## Liên kết hết hạn

Nhiều trang tạo liên kết chỉ dùng được một lúc. Khi đó:

1. Mở lại trang bạn đã tải và sao chép liên kết mới.
2. Bấm chuột phải vào lượt tải bị lỗi hoặc đang tạm dừng, chọn **Thay đường dẫn**.
3. Dán liên kết mới rồi bấm **Tải tiếp**.

UDM kiểm tra đó có đúng là cùng một tệp. Nếu khác, phần đã tải vẫn được giữ nguyên.

## Kiểm tra tệp tải về

Nếu trang web cho mã kiểm tra, mở **Nâng cao** khi thêm lượt tải và dán vào, ví dụ `sha256:9f86d0…`. UDM nhận SHA-256, SHA-512, SHA-1, MD5 và BLAKE3. Mã không khớp thì lượt tải báo lỗi chứ không báo hoàn tất.

## Xoá

- **Chuyển vào Thùng rác**: bỏ cả tệp lẫn dòng trong danh sách.
- **Xóa khỏi danh sách**: giữ tệp đã tải xong. Phần đang tải dở bị xoá.
- **Dọn mục đã xong**: bỏ các dòng đã xong, giữ tệp.
