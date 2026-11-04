# Phiếu nghiên cứu Qwen — popup download, tray và browser extension

Vai trò: researcher và người phản biện. Chỉ nghiên cứu, không code/patch, không
thay repository. Codex chịu trách nhiệm quyết định và triển khai; Antigravity
review code. Người dùng chuyển tài liệu giữa các agent.

UDM là companion nhẹ, nhanh, ổn định; Rust engine + Slint1.6 software renderer.
Mục tiêu trước mắt: Windows11 x64 stable; EN/VI, dark/light, accent. Offline-first,
không telemetry, không admin, không registry/services/scheduled tasks. Không mở
rộng nền tảng hay thuật toán engine trước khi bản Windows ổn định. Engine đã có
queue, pause/resume, Range, checksum và CLI. Browser integration chưa triển khai.

## Cách trả lời

Mỗi đề xuất cần: khuyến nghị chính, lựa chọn thay thế, đánh đổi CPU/RAM/stability,
nguồn chính thức có deep-link và ngày kiểm tra, trạng thái đã xác minh/chưa biết,
test có thể tái hiện trên Windows11. Không coi benchmark suy đoán là ngân sách.
Phân biệt API được tài liệu bảo đảm với quan sát thực nghiệm. Không tự sửa chính
sách sản phẩm để một phương án trở nên khả thi. Nêu mâu thuẫn và đề xuất cách
giữ nguyên quy ước trước. Không dùng blog tổng hợp làm nguồn duy nhất.

## Thư viện giao diện có sẵn của chủ dự án

Đã có cino-ui0.1.0 tại D:\projects\slint-ui, gồm Theme/Lang, AppearanceGroup,
TextField, Dialog, ListSheet, Flyout, tray/icon và Windows/window helpers. Nguồn
thư viện nhắm Slint1.18; UDM đang tích hợp snapshot phần UI qua entry tương thích
1.6, chưa bật Rust helpers. Flyout được chính README ghi là thử nghiệm, chưa có
phần Rust. Nghiên cứu cần ưu tiên tái dùng những phần này nhưng phải chỉ ra chỗ
chưa production-ready/API khác phiên bản. Đặc biệt kiểm tra helper system-theme/
tray có đọc registry, cần event loop hay đăng ký hệ thống không; không tự bật các
helper chỉ vì có sẵn. Chưa đề xuất đổi logo Usagi sang logo của app khác trong thư viện.

## A. Popup download — chốt ngữ nghĩa trước

1. Phân biệt ba loại: hộp xác nhận thêm link, cửa sổ tiến trình task và thông báo
   hoàn tất/lỗi. Loại nào cần cho stable? Đề xuất flow tối thiểu từng loại, không
   tự biến mọi task thành một cửa sổ riêng hay cướp focus khi nhận link.
2. Link do paste, CLI, extension hoặc app gửi vào nên mở cửa sổ nào? Đưa state
   machine từ nhận link → xác nhận → queue → downloading → verifying → completed/
   failed; tránh task trùng khi người dùng bấm lại hoặc gửi đồng thời.
3. Popup xác nhận cần những trường nào (filename, URL, destination, size nếu biết,
   checksum tùy chọn, start paused)? Những gì chỉ được probe sau khi người dùng
   cho phép tải? Xử lý URL hết hạn, redirect, size chưa biết và signed URL thế nào?
4. Slint1.6 có thể dùng Dialog/Window nào? So sánh một window tái sử dụng với
   nhiều window; owner/focus, modal/nonmodal, DPI đa màn hình, taskbar, Escape,
   keyboard, minimize/tray và đóng popup nhưng giữ engine chạy.
5. Có cần cửa sổ tiến trình riêng khi đã có detail panel? Cách hợp nhất task theo
   ID, tránh snapshot lịch sử không giới hạn, dừng chart khi ẩn, không nhân timer.
6. Phân biệt Completed và checksum Verified. Hiển thị mismatch, file missing,
   destination conflict và retry mà không khiến người dùng hiểu nhầm đã an toàn.
7. Toast native Windows có cần đăng ký app/shortcut/AUMID/COM hoặc registry không?
   Có phương án portable tuân thủ no-registry không? Nếu không, đề xuất thông báo
   trong app/tray thay thế, không giả định có quyền thay đổi quy ước.

## B. Tray icon và menu

8. So sánh trực tiếp Shell_NotifyIconW với crate Rust hiện hành, kèm version/MSRV,
   dependency tree, Slint/winit message-loop integration và maintenance. Chỉ chọn
   sau khi kiểm tra tương thích stack, không mặc định thêm event loop thứ hai.
9. Xử lý explorer.exe restart/TaskbarCreated, icon bị ẩn trong overflow, sleep/
   wake, DPI đổi, phiên đăng nhập khóa/mở và app crash thế nào? Có cần registry?
10. Đề xuất menu EN/VI tối thiểu: Show/Hide, Add URL, Pause/Resume all, Exit; quy
    tắc enable theo trạng thái. Phân biệt Close window, Minimize to tray và Exit;
    Exit chờ worker/flush DB, có downloads thì xác nhận ra sao, không mất tiến độ.
11. Quy tắc left click/double-click/right click, focus menu, keyboard, đóng menu
    và truy cập app khi icon chưa được tạo hoặc shell không còn hoạt động.
12. Bộ icon .ico/vector cần những kích thước và trạng thái nào ở100–200% DPI,
    light/dark/high contrast? Nhận diện thỏ rõ ở16px; có cần trạng thái pause/error
    hay giữ icon tĩnh? Tránh animation/polling nền không cần thiết.
13. Accent có nên đổi màu tray/taskbar/window icon? Windows11 hỗ trợ gì ở runtime,
    icon pinned/cache/app identity có giới hạn nào? Tách taskbar instance, pinned
    shortcut và Explorer file icon. Không hứa đổi màu đồng bộ mọi bề mặt.
14. Cách đo idle CPU/RAM của window mở, minimized và tray, và active downloads cùng
    workload. Nêu thiết bị/công cụ/khoảng đo cần ghi nhận; chưa tự đặt budget.

## C. Extension — nghiên cứu lựa chọn, chưa mặc định ship trước stable

15. Cần extension ngay cho stable hay menu Send to UDM là đủ cho đợt sau? So sánh
    manual context-menu gửi link với tự động intercept downloads. Đưa quyền tối
    thiểu cho từng phương án; tránh xin toàn bộ browsing/download history.
16. Chromium MV3 (Chrome/Edge) và Firefox hiện yêu cầu gì về service worker,
    downloads/webRequest, host permissions và user gesture? Dẫn docs chính thức;
    không áp quyền/capability Chromium sang Firefox một cách máy móc.
17. So sánh Native Messaging với loopback IPC và cơ chế khác: setup portable,
    no-registry/no-admin, authentication, extension origin allow-list, CORS/CSRF,
    DNS rebinding, port probing và tấn công từ website cục bộ. Native Messaging
    có bắt buộc host registration không? Nếu mâu thuẫn no-registry thì nêu rõ.
18. Nếu cần localhost listener: ai khởi động, lúc nào bật/tắt, bind address, token
    pairing/rotation, giới hạn payload/rate/connections, timeout, schema version,
    xác thực sender, chống replay/duplicate và không public ra LAN. Cách giữ mặc
    định tắt và không có service/background beacon.
19. Một link cần Cookie/Authorization/Referer nên xử lý thế nào? Mặc định chỉ gửi
    URL, tuyệt đối không thu toàn bộ cookie profile. Nếu cần thông tin xác thực,
    phải có explicit consent theo task, bảo mật log/DB/IPC và xóa khi xong. Đề xuất
    không hỗ trợ thay vì làm rò rỉ credentials khi không có phương án chắc chắn.
20. Chặn SSRF/path/command injection từ dữ liệu extension ra sao? Chỉ HTTP(S),
    filename/path do engine kiểm soát, không thực thi shell; private-network URL
    có thể là nhu cầu hợp pháp nhưng không được website âm thầm điều khiển app.
21. Khi UDM chưa chạy, browser download đang bắt đầu, server trả signed URL, POST
    download, blob/data URL, DRM hoặc file cần session: những ca nào phải từ chối
    hay để browser xử lý? Không tự động cancel browser trước khi UDM nhận bền vững.
22. Định nghĩa ack bền vững, task-ID/idempotency-key và retry khi worker extension
    bị suspend/restart. Một payload gửi lại không được tạo nhiều download.
23. Store review/distribution/update của extension cần account/network/permissions
    nào? Giữ quyền cập nhật extension tách khỏi chính sách update của desktop UDM;
    không thêm updater vào desktop như hệ quả của extension.

## D. Đầu ra mong muốn

- Một bảng quyết định: stable Windows11 / sau stable / chưa nên làm, có lý do.
- Một flow UX EN/VI cho popup và tray; liệt kê trạng thái lỗi/cancel/focus.
- Một sơ đồ trust boundary cho extension↔app, threat model và quyền tối thiểu.
- Danh sách API/crate đã xác minh, mâu thuẫn no-registry, câu hỏi còn mở cho Codex.
- Ma trận test Windows11: portable, app chưa chạy, mất Explorer, high DPI,
  nhiều task, IPC giả mạo, extension restart và mất mạng; bằng chứng cần thu.
- Tối đa5 quyết định thực sự cần người dùng chốt. Không gửi code hoặc pseudocode
  mang dáng vẻ patch khi chưa xác minh API/phiên bản.
