# Feature comparison — UDM trước release

Ngày kiểm tra nguồn: 2026-11-05. So theo tài liệu hãng, không phải benchmark độc
lập hay kết luận về mức an toàn/privacy của sản phẩm khác.

| App | Tính năng xác nhận ở nguồn chính thức | Áp dụng cho UDM |
|---|---|---|
| IDM | Browser capture theo danh sách file type, category gợi ý save folder, context menu/manual fallback | Capture + exclusions và category cùng một engine policy |
| FDM hiện hành | Organize theo type/predefined folder, scheduler start/pause, traffic modes | Rule/subfolder; có thể cân nhắc lịch và giới hạn tốc độ |
| Neat Download Manager | Browser extension, pause/resume, bandwidth limit đang tải, renew expired downloads | Browser handoff có fallback; bandwidth và refresh link là ứng viên |

Nguồn primary đã mở:
- [IDM starting downloads](https://www.internetdownloadmanager.com/support/using_idm/starting.html)
- [FDM features](https://www.freedownloadmanager.org/features.htm) — dùng mục current, không gán feature legacy 3.9 cho bản mới.
- [Neat official](https://www.neatdownloadmanager.com/index.php/en/) — không dùng các domain tương tự tên app làm primary.

## Ba feature bổ sung đề xuất, chưa được tính là đã duyệt triển khai

1. **Giới hạn tốc độ tổng + nhanh chuyển unlimited/limited.** Giúp download nhanh
   mà không chiếm hết đường truyền. Dùng budget/token bucket ở engine, không mỗi
   segment một timer mới. Đo throughput/CPU/jitter, không throttling bằng sleep UI.
2. **Lịch chạy/tạm dừng hàng đợi khi UDM đang mở.** Hữu ích khi muốn tải ngoài giờ.
   Không Windows scheduled task/service, không tự wake máy; lưu time zone/DST và
   nói rõ không chạy khi app tắt. Không thêm auto power-off hoặc chạy command.
3. **Thay link hết hạn mà vẫn giữ phần tải hợp lệ.** Chỉ resume nếu validator/size
   và object identity tương thích; nếu không phải báo restart. Không ghép hai file
   khác nhau vì trùng tên/đuôi. User tự lấy link mới, không scrape login/cookies.

Đây là đề xuất Codex sau đối chiếu; Qwen phản biện ưu tiên/chi phí trong phiếu mới.
Không thêm torrent/magnet, cloud sync, remote control, DRM capture hoặc clipboard
monitoring nền. Không hứa các feature khác đã có hoặc đẩy vào release gate cũ.

## Browser engineering sources đã mở

- [Chrome downloads API](https://developer.chrome.com/docs/extensions/reference/api/downloads)
- [Firefox downloads.onCreated](https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/API/downloads/onCreated)
- [Firefox Native Messaging](https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/Native_messaging)

Event download được tạo không chứng minh 0 byte đã ghi; phải xác minh từng browser
và fallback trước khi hứa auto capture. Không suy H3 từ tên file/URL extension.
