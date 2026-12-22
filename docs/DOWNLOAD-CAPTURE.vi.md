## Download capture (0.7.0)

### Download capture làm gì

Khi bạn bắt đầu tải tệp trên Chromium hoặc Firefox (và các trình duyệt nhân Gecko như Zen), tiện ích mở rộng UDM sẽ giữ các lượt tải hợp lệ lại trước khi trình duyệt tự lưu và chuyển sang cho UDM xử lý:

* **Chromium**: `downloads.onDeterminingFilename` tạm giữ lượt tải hợp lệ trong lúc tiện ích gửi offer tải xuống tới UDM qua kết nối WebSocket nội bộ (loopback).

* **Firefox / Gecko**: `webRequest.onHeadersReceived` kiểm tra phản hồi hợp lệ và chỉ hủy lượt tải phía trình duyệt khi UDM nhận offer.

* **Quy tắc lọc**: UDM đối chiếu tên tệp và MIME type theo bộ quy tắc capture (tệp nén, bộ cài, disk image, media, tài liệu và danh sách loại trừ của bạn).

### Media trên trang

Khi trang phát media, tiện ích ghi nhận tệp video, tệp âm thanh và danh sách phát HLS hoặc DASH mà trình phát tải về. Tiện ích chỉ đọc địa chỉ và header của những yêu cầu mà trang vốn đã gửi, không tự gửi yêu cầu nào và không làm chậm việc xem. Cửa sổ tiện ích liệt kê những gì tìm thấy, và một nút hiện ở góc video khi đưa chuột lên video. Không có gì được chuyển sang UDM cho đến khi bạn bấm.

* Phát trực tiếp và media được bảo vệ bản quyền (DRM) không tải được; bấm nút sẽ thấy lý do.

* UDM không hỗ trợ tải từ YouTube: không có nút, không có danh sách.

* **Tắt nút** cho một trang web bằng dấu × trên nút hoặc trong cửa sổ tiện ích, hoặc tắt hẳn trong **Tùy chọn > Hiện nút tải trên video**.

### Request context (mặc định BẬT) và dữ liệu được gửi

Để UDM tải được tệp từ các trang yêu cầu đăng nhập hoặc kiểm tra phiên, tùy chọn **"Send cookies and sign-in headers to UDM"** được **bật mặc định** trong Settings của UDM.

Khi tiện ích gửi offer tới UDM, dữ liệu bao gồm:

* URL tải (`url` và `final_url`), HTTP method, `Referer`, `User-Agent` và chuỗi redirect.

* Các request header đã lọc (loại bỏ proxy header).

* **Header `Cookie` và `Authorization`**, cùng raw request body nếu có (khi chế độ gửi context đang bật).

* Thông tin gợi ý từ phản hồi (`Content-Length`, tên tệp từ `Content-Disposition`, `Accept-Ranges`).

Trước khi bàn giao, request context chỉ nằm trong bộ nhớ tạm (RAM) của tiện ích trong thời gian ngắn (30 giây, tối đa 256 mục) và không ghi xuống đĩa. Với media trong danh sách của cửa sổ tiện ích, địa chỉ, địa chỉ trang và header của yêu cầu nằm trong vùng lưu theo phiên (chỉ trong bộ nhớ) cho đến khi thẻ mở trang khác hoặc đóng lại. Sau khi bàn giao, UDM lưu ở trạng thái mã hóa trên đĩa.

### Cách tắt

* **Chỉ tắt gửi cookie và sign-in header (vẫn giữ Download capture)**: Mở UDM **Settings > Browser integration** và bỏ chọn **"Send cookies and sign-in headers to UDM"**. Tiện ích sẽ loại bỏ `Cookie` và `Authorization` ngay tại nguồn trước khi gửi offer.

* **Tắt hoàn toàn Download capture**:

  * Trong UDM **Settings > Browser integration**, bỏ chọn **"Capture downloads in the browser"**, hoặc

  * Trong popup hoặc trang **Tùy chọn** của tiện ích, tắt **"Chuyển lượt tải sang UDM"**. Thay đổi được lưu ngay (bạn cũng có thể thêm tên miền hoặc đuôi tệp vào mục **Không chuyển sang UDM với**).

### Cửa sổ Incognito và Private

Mọi lượt tải và request từ cửa sổ **Incognito** (Chromium) hoặc **Private** (Firefox / Gecko) **không bao giờ bị capture**. Tất cả listener của capture thoát ngay khi `incognito` là true, nên dữ liệu duyệt web riêng tư không bao giờ đi vào bộ nhớ tạm hay gửi sang UDM.

### Luồng trả về trình duyệt trên `sent.html`

Khi UDM tiếp nhận một lượt tải, tiện ích mở trang `sent.html` để hiển thị trạng thái bàn giao trực tiếp (tên tệp, host nguồn và trạng thái: đang chờ, đang tải, đã trả về hoặc đã hủy). Trang này chỉ lưu metadata tối thiểu (`tx`, tên tệp, host, trạng thái, mốc thời gian) trong `storage.session` - cookie, header và request body không bao giờ đi vào `sent.html`.

* **Show in UDM**: Xuất hiện khi lượt tải đã vào UDM và đưa cửa sổ UDM lên để xem tác vụ đó.

* **Download in browser instead**: Trả lượt tải về lại cho trình duyệt và tạm bỏ qua capture lại URL đó trong 120 giây để trình duyệt tự tải xuống trực tiếp.
