# Chính sách quyền riêng tư của tiện ích Universal Download Manager

Bản dự thảo cho 0.6.2, soạn ngày 10-12-2026. Chỉ công bố sau khi kiểm tra các trường dữ liệu của bản hotfix cuối cùng, gồm Referer.

[English](PRIVACY.en.md) | [Quyền riêng tư của ứng dụng máy tính](../PRIVACY.md)

Chính sách này áp dụng cho tiện ích trình duyệt và việc chuyển giao sang UDM trên cùng máy Windows. Tiện ích không có đo lường từ xa, quảng cáo hay báo cáo sự cố từ xa. Nhà phát triển không nhận lịch sử tải xuống hoặc dữ liệu sử dụng tiện ích của bạn.

## Tích hợp tải xuống

Khi bật tiếp nhận, tiện ích theo dõi các lượt tải HTTP(S) đủ điều kiện đang diễn ra. Tiện ích đọc URL tải, URL cuối sau chuyển hướng nếu có, gợi ý tên/kích thước tệp và mã lượt tải của trình duyệt. Lệnh trong menu chuột phải có thể gửi URL liên kết, ảnh hoặc trang/khung qua cùng quy trình. Tiếp nhận mặc định được bật khi tiện ích đang bật, tùy theo danh sách loại trừ và việc đăng ký chương trình native riêng biệt.

Tiện ích gửi yêu cầu tải bằng GET, mã giao dịch và trạng thái đến UDM-host trên cùng máy qua Native Messaging. Tiện ích gửi số phiên bản để kiểm tra tương thích. Phiên bản 0.6.2 cũng chuyển URL trang giới thiệu (Referer) khi trình duyệt cung cấp; UDM có thể dùng khi thăm dò tệp và yêu cầu từng phân đoạn. URL và Referer có thể chứa mã riêng tư hoặc thông tin nhận dạng. Phiên bản này không đọc hoặc chuyển tiếp cookie trình duyệt, tiêu đề Authorization hay nội dung trang.

UDM-host liên lạc với ứng dụng UDM đang chạy qua cơ chế nội bộ của Windows. Trong quá trình chuyển giao, bản tải của trình duyệt bị hủy và mục lịch sử tải tương ứng bị xóa. UDM hiển thị giao diện quyết định/chọn nơi lưu và giữ bản ghi tác vụ/phục hồi cục bộ. Nếu ứng dụng không khả dụng trước khi chấp nhận, tiện ích thử khởi tạo lại lượt tải trong trình duyệt. Sự cố về sau có thể cần bạn xử lý; không bảo đảm tự phục hồi trong mọi trường hợp.

## Lưu trữ cục bộ và thời gian lưu

storage.local lưu thiết lập tiếp nhận/loại trừ/giao diện tải, bản ghi chuyển giao đang chờ có URL và gợi ý tệp, cùng tối đa 20 kết quả cần chú ý. Bản ghi có thể chứa tên tệp hoặc URL, thời điểm, mã giao dịch/lượt tải, trạng thái và tham chiếu tác vụ. Bản ghi đang chờ được xóa khi quy trình kết thúc ổn định; bản ghi phục hồi chưa giải quyết có thể còn lại. Nhật ký được giữ đến khi xóa, bị bản ghi mới thay thế hoặc gỡ tiện ích. Nút Xóa chỉ xóa kết quả cũ cần chú ý, không xóa giao dịch đang chờ còn hoạt động. Việc gỡ tiện ích xóa dữ liệu cục bộ theo cách trình duyệt xử lý thao tác gỡ.

UDM giữ lịch sử tác vụ, nhật ký chuyển giao và chẩn đoán cục bộ riêng. Xóa bản ghi tiện ích không xóa dữ liệu ứng dụng hoặc tệp đã tải. Thoát UDM trước khi xóa dữ liệu ứng dụng; xóa tệp đã tải riêng nếu muốn. Chính sách của ứng dụng máy tính mô tả thư mục dữ liệu, trình cập nhật và các chức năng khác.

## Kết nối mạng và chia sẻ

Mã chạy của tiện ích không tự gửi yêu cầu HTTP ra ngoài và không gửi dữ liệu phân tích cho nhà phát triển. Native Messaging và xử lý trạng thái diễn ra trên máy của bạn. UDM thực hiện lượt tải qua mạng: máy chủ đích, địa chỉ chuyển hướng, bộ phân giải DNS và proxy có thể nhận thông tin cần thiết, gồm Referer nếu được cung cấp. Kiểm tra cập nhật của ứng dụng được mô tả riêng; cập nhật qua cửa hàng trình duyệt cũng dùng mạng. Chuyển giao cục bộ không có nghĩa mọi dữ liệu tải xuống đều nằm lại trên máy.

Chúng tôi không bán dữ liệu tiện ích, dùng để quảng cáo, đánh giá tín dụng hoặc quyết định cho vay, hay chuyển giao cho mục đích không liên quan. Việc dùng thông tin từ API trình duyệt tuân thủ Chính sách dữ liệu người dùng Chrome Web Store, gồm yêu cầu Sử dụng có giới hạn (Limited Use). Tiện ích không cho nhà phát triển truy cập từ xa vào bản ghi cục bộ.

## Điều khiển và liên hệ

Bạn có thể tắt tiếp nhận trong bảng tiện ích hoặc Tùy chọn, thêm loại trừ theo URL/tên miền/đuôi tệp, hoặc tắt/gỡ tiện ích. Với Chromium, bạn có thể đổi tùy chọn ẩn giao diện tải của trình duyệt; Firefox không dùng API này. Tắt tích hợp trình duyệt trong UDM để hủy đăng ký chương trình native. Những thao tác đó không xóa tệp/lịch sử tác vụ hiện có. Chưa bật quyền chạy trong cửa sổ riêng tư cho đến khi hành vi lưu dữ liệu được kiểm tra trên bản nộp.

Liên hệ: [hỗ trợ UDM](https://github.com/iamcino/UDM/issues). Không đăng công khai URL riêng tư, thông tin đăng nhập hoặc nhật ký cục bộ. Thay đổi cách xử lý dữ liệu phải đi kèm chính sách cập nhật và sự đồng ý cần thiết trước khi nộp.
