# Store listing copy for 0.6.2

Drafts bound to final hotfix verification. No cookie/session capture or guaranteed recovery claims. Windows UDM desktop app required. Homepage: https://github.com/iamcino/UDM ; support: https://github.com/iamcino/UDM/issues . Privacy URL is populated only after public hosting verification.

## Per-store fields

| Store | Title EN / VI | Short description EN / VI | Category | Locales |
|---|---|---|---|---|
| Chrome | Universal Download Manager / Universal Download Manager | Send browser downloads to the local UDM app. / Chuyển tải xuống từ trình duyệt sang UDM trên máy. | Productivity; choose Workflow & Planning if dashboard uses subcategories | English, Vietnamese; manifest localization may be needed to enable dashboard locales |
| Firefox AMO | Universal Download Manager / Universal Download Manager | Send browser downloads to the local UDM app. / Chuyển tải xuống từ trình duyệt sang UDM trên máy. | Download Management | en-US and vi; Windows desktop only, not Android |
| Edge | Universal Download Manager / Universal Download Manager | Send browser downloads to the local UDM app. / Chuyển tải xuống từ trình duyệt sang UDM trên máy. | Productivity | en-US and vi; name/short text derive from manifest, requiring localized manifest for translated values |

Both short strings fit Chrome's 132-character manifest description bound and AMO's 250-character summary bound. The present manifest description remains longer/different English copy; do not claim these drafts are already in the package. Preserve the product title consistently. Category labels can change; select the closest available productivity/download category without unrelated tags.

## Long description EN - use for each store

Universal Download Manager connects your browser downloads to the UDM desktop application on Windows. Install and start UDM separately, then enable browser integration in UDM. The extension needs the local UDM native host; it is not a standalone download engine.

With capture enabled, eligible in-progress HTTP and HTTPS downloads are handed to UDM, where you choose how to proceed. You can also use the right-click menu to send a link, image or current page URL to UDM. Turn capture off or add exclusions by URL, host or file extension when you want the browser to handle a download.

The toolbar popup shows outcomes that need attention. Options let you change capture and exclusions. Chromium builds also offer a preference to hide duplicate browser download UI while capture is enabled; Firefox does not use that API.

Download metadata is passed to the app on your own computer through Native Messaging. The extension has no telemetry or advertising and makes no external HTTP requests of its own. UDM contacts the requested download destinations to obtain files. Local storage includes settings, pending handoff records and attention outcomes; see the privacy policy for details.

The browser copy is cancelled and its browser history entry removed during handoff. If the app is unavailable before accepting the handoff, the extension attempts to restart the download in the browser. Some interruptions require manual attention. This version does not forward browser cookies or Authorization headers, so downloads requiring the browser's login session may not work in UDM. Requires Windows and the separately installed UDM desktop app; no UDM account is needed.

## Mô tả dài VI - dùng cho từng cửa hàng

Universal Download Manager kết nối chức năng tải của trình duyệt với ứng dụng UDM trên Windows. Cài và chạy UDM riêng, sau đó bật tích hợp trình duyệt trong UDM. Tiện ích cần chương trình native của UDM trên máy; đây không phải bộ máy tải độc lập.

Khi bật tiếp nhận, các lượt tải HTTP và HTTPS đủ điều kiện đang diễn ra được chuyển sang UDM để bạn quyết định cách xử lý. Bạn cũng có thể dùng menu chuột phải để gửi URL liên kết, ảnh hoặc trang hiện tại đến UDM. Tắt tiếp nhận hoặc thêm loại trừ theo URL, tên miền hoặc đuôi tệp khi muốn trình duyệt tự tải.

Bảng tiện ích hiển thị các kết quả cần chú ý. Trang Tùy chọn cho phép thay đổi tiếp nhận và danh sách loại trừ. Bản Chromium còn có tùy chọn ẩn giao diện tải trùng lặp của trình duyệt khi bật tiếp nhận; Firefox không dùng API này.

Thông tin lượt tải được gửi đến ứng dụng trên chính máy của bạn qua Native Messaging. Tiện ích không có đo lường từ xa hoặc quảng cáo và không tự gửi yêu cầu HTTP ra ngoài. UDM kết nối với máy chủ tải mà bạn yêu cầu để lấy tệp. Dữ liệu cục bộ gồm thiết lập, bản ghi chuyển giao đang chờ và kết quả cần chú ý; xem chính sách quyền riêng tư để biết chi tiết.

Bản tải của trình duyệt bị hủy và mục lịch sử tải tương ứng bị xóa khi chuyển giao. Nếu ứng dụng không khả dụng trước khi chấp nhận, tiện ích thử khởi tạo lại lượt tải trong trình duyệt. Một số sự cố cần xử lý thủ công. Phiên bản này không chuyển cookie trình duyệt hoặc tiêu đề Authorization, nên tệp cần phiên đăng nhập của trình duyệt có thể không tải được trong UDM. Cần Windows và ứng dụng UDM cài riêng; không cần tài khoản UDM.

## Store-specific additions

- Chrome: append "Chromium download UI can be hidden while capture is on." / "Có thể ẩn giao diện tải Chromium khi bật tiếp nhận."
- AMO: append "Firefox desktop on Windows only. Data is sent to the local UDM application; see the install-time disclosure." / "Chỉ dành cho Firefox máy tính trên Windows. Dữ liệu được gửi đến UDM trên cùng máy; xem thông báo khi cài đặt." Do not submit this promise until FF-CONSENT is implemented.
- Edge: append "Enable browser integration for this Edge store extension ID in UDM." / "Bật tích hợp trình duyệt trong UDM cho đúng mã tiện ích từ cửa hàng Edge."

Final submitter must replace the policy draft banner with the verified version/date and link the actual approved installer. Release notes are outside this file and require changelog_discipline; no release-note draft is supplied here.
