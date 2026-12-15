# Chính sách quyền riêng tư của tiện ích UDM - 0.7.0

Ngày 15 tháng 12 năm 2026 | [English](PRIVACY.en.md)

## Khi nào tiện ích theo dõi yêu cầu

Để đối chiếu lượt tải với yêu cầu ban đầu, tiện ích lắng nghe các sự kiện mạng trên nhiều trang web, kể cả trong khung trang và qua XMLHttpRequest. Tiện ích tạm giữ thông tin yêu cầu trong bộ nhớ ngay cả khi yêu cầu không dẫn đến lượt tải. Tắt tính năng bắt lượt tải sẽ dừng chuyển giao tự động. Tiện ích vẫn lắng nghe các sự kiện này. Để dừng theo dõi, hãy vô hiệu hóa tiện ích. Tiện ích không hoạt động trong chế độ duyệt web riêng tư.

Tính năng bắt lượt tải được bật mặc định. Với lượt tải HTTP(S) đủ điều kiện, tiện ích có thể gửi đề nghị chuyển giao cho UDM trước khi bạn quyết định có tiếp tục hay không. Bạn cũng có thể nhấp chuột phải vào liên kết, ảnh hoặc trang để bắt đầu tải.

## Dữ liệu có thể có trong đề nghị chuyển giao

- **Thông tin xác thực** - cookie và tiêu đề Authorization có thể cho phép truy cập tệp riêng tư hoặc tài khoản.
- **Lịch sử duyệt web** - URL ban đầu, URL cuối cùng, các bước chuyển hướng và URL trang giới thiệu.
- **Hoạt động của người dùng** - cách bắt đầu lượt tải, phương thức yêu cầu và mã định danh của thẻ, khung trang, yêu cầu và lượt tải.
- **Nội dung trang web** - các tiêu đề yêu cầu đã lọc, chuỗi nhận diện trình duyệt, phần thân yêu cầu nếu có (gồm trường biểu mẫu hoặc dữ liệu thô), trạng thái phản hồi, tên, loại và kích thước tệp cùng khả năng tải theo khoảng byte. Đề nghị không chứa tiêu đề trang, văn bản hiển thị trên trang hay phần thân phản hồi.

Trong phần tích hợp trình duyệt của UDM, tùy chọn gửi cookie và tiêu đề đăng nhập được bật mặc định. Sau khi nhận thiết lập tắt, tiện ích loại Cookie và Authorization khỏi đề nghị. Các tiêu đề khác, URL và trường biểu mẫu vẫn có thể chứa dữ liệu nhạy cảm.

## Nơi nhận dữ liệu

Tiện ích chỉ gửi đề nghị chuyển giao đến UDM trên máy của bạn. Native Messaging kết nối trình duyệt với chương trình hỗ trợ cài trên máy. Chương trình này có thể khởi động UDM và giúp thiết lập kết nối WebSocket cục bộ tại 127.0.0.1. Native Messaging cũng là kênh dự phòng.

Tiện ích không gửi dữ liệu đo lường từ xa, không hiển thị quảng cáo, không bán dữ liệu, không chia sẻ với bên thứ ba và không tải lịch sử duyệt web lên dịch vụ từ xa. Để lấy tệp, UDM hoặc trình duyệt kết nối với trang tải và có thể gửi dữ liệu yêu cầu liên quan, kể cả thông tin xác thực.

## Lưu trữ và quản lý dữ liệu

Tiện ích giữ toàn bộ đề nghị trong bộ nhớ. Nếu có, vùng lưu trữ theo phiên giữ thông tin kết nối và trạng thái chuyển giao. Vùng lưu trữ cục bộ của tiện ích giữ tùy chọn, danh sách loại trừ, lượt chuyển giao đang chờ và các mục cần chú ý. Các bản ghi này có thể chứa URL, địa chỉ trang giới thiệu và tên tệp. Nút Xóa trong bảng tiện ích xóa lịch sử các mục cần chú ý và giữ lại các lượt chuyển giao chưa giải quyết.

Trên Windows, UDM có thể lưu ngữ cảnh yêu cầu của tác vụ chưa hoàn tất bằng cơ chế bảo vệ dữ liệu Windows (DPAPI) cho người dùng hiện tại. Khi ghi tác vụ đã hoàn tất, UDM bỏ phần ngữ cảnh được bảo vệ này. Xóa trong bảng tiện ích không ảnh hưởng đến tác vụ trong ứng dụng UDM.

[Hỗ trợ](https://github.com/iamcino/UDM/issues) - hãy bỏ URL riêng tư và thông tin đăng nhập khỏi báo cáo công khai.
