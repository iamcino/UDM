# Codex review — phản hồi popup/tray/extension của Qwen

Ngày: 2026-11-04. Đây là đánh giá tài liệu, không phải chấp thuận triển khai.
Phản hồi gốc được lưu nguyên nội dung tại
[qwen-popup-tray-extension-response-2026-11-04.md](qwen-popup-tray-extension-response-2026-11-04.md).

## Kết luận về trùng lặp

Không phải một yêu cầu mới bị giao trùng: phản hồi trả lời đúng phiếu 23 câu
[qwen-popup-tray-extension-research-2026-11-04.md](qwen-popup-tray-extension-research-2026-11-04.md).
Có lặp bối cảnh và các quyết định đã có. Không cần Qwen viết lại tổng quan.

| Nhóm | Đánh giá | Xử lý |
|---|---|---|
| Nhẹ, Windows-first, EN/VI, dark/light, accent, không telemetry/registry | Bối cảnh đã chốt | Giữ làm ràng buộc, không nghiên cứu lại |
| Theme/Lang/AppearanceGroup/TextField là candidate | Lạc hậu so với repo: đã tích hợp, có adapter Slint 1.6 và delta được ghi nhận | Dùng UDM-INTEGRATION.md và handoff hiện có; không yêu cầu audit lại toàn bộ |
| Selection/bulk/Task Detail, screenshot và QA native | Trùng phần Garen/Darius đang làm | Không giao cho Qwen, không đổi ownership |
| Popup có điều kiện, không cướp focus; tray lifecycle và menu | Bổ sung phù hợp nhưng còn là proposal | Hỏi tiếp cách chứng minh tính khả thi, chưa code |
| Crate/MSRV/event-loop, toast portable, browser registration | Chưa trả lời hết phiếu cũ; nhiều nguồn chỉ “cần xác minh” | Vòng 2 chỉ bổ sung bằng chứng và sửa phát biểu |
| Extension và IPC chi tiết | Hữu ích để lưu, chưa nằm trong triển khai stable | Đóng băng thiết kế; chỉ sửa lỗi thực tế trong phản hồi, không mở nghiên cứu mới |

## Các điểm cần sửa hoặc làm rõ

1. Tray tooltip không tương đương thông báo hoàn tất khi người dùng không hover.
   Tách tooltip, notification-area balloon và native toast; không hứa delivery.
2. “Registration” của Win32 không đồng nghĩa ghi Registry. RegisterHotKey gắn
   hotkey với window/thread message queue. Không bật global hotkey cho stable
   chỉ vì vậy; sửa lý do loại bỏ cho chính xác.
3. Chrome context menu link dùng OnClickData.linkUrl; srcUrl thuộc phần tử có
   src. Không dùng ví dụ srcUrl làm đại diện mọi hyperlink.
4. Chrome Native Messaging trên Windows theo tài liệu chính thức cần key HKCU
   hoặc HKLM trỏ manifest. No-admin không giải quyết no-registry. Không còn nên
   mô tả chỉ là “có thể” đối với đường tích hợp Chrome được tài liệu hóa.
5. “Không second event loop” phải phân biệt hai GUI runtimes với Win32 message
   dispatch/hidden window cần cho tray. Chưa có bằng chứng rằng mọi message
   thread phụ đều sai; phải so lifetime, thread affinity và bridge vào Slint.
6. Explorer file icon của EXE có thể đến từ resource của binary; không mặc định
   cần shell registration. Tách EXE resource, window icon, running taskbar và
   pinned shortcut/cache. Accent runtime không bảo đảm đổi mọi bề mặt.
7. Không đưa Completed → Verified thành state machine engine bắt buộc. Diễn tả
   kết quả tải và mức xác minh độc lập; đối chiếu semantics hiện tại trước khi
   đề nghị thay schema/status. Không có expected hash không được gọi authenticated.
8. Unique URL+destination+filename không thay được idempotency: cùng URL có thể
   được user tải chủ ý nhiều lần. Mapping key→task và payload conflict cần atomic,
   nhưng đây chỉ là ghi chú hậu stable, không yêu cầu sửa DB/engine hiện nay.
9. FlushFileBuffers không chứng minh shutdown ordering của engine/redb. Chỉ yêu
   cầu contract cần có, không quy định một chuỗi flush/sync mới khi chưa đọc code.
10. Phân biệt dự đoán, docs bảo đảm và runtime NOT RUN. Không gắn ngày “đã kiểm
    tra” cho một danh mục link chưa mở. Dọn các mảnh chữ Trung lẫn vào bản tiếng Việt.

## Nguồn Codex kiểm tra ngày 2026-11-04

Đây là kiểm tra tài liệu, không test Windows/runtime.

- [Shell_NotifyIconW](https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-shell_notifyiconw): add/modify/delete, version và focus. Re-add cần set version lại.
- [RegisterHotKey](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey): registration gắn window/thread và message queue.
- [Chrome contextMenus](https://developer.chrome.com/docs/extensions/reference/api/contextMenus): linkUrl khác srcUrl.
- [Chrome Native Messaging — host location](https://developer.chrome.com/docs/extensions/develop/concepts/native-messaging#native-messaging-host-location): Windows registry key trỏ manifest.
- [UDM cino integration](../crates/gui/vendor/cino-ui/UDM-INTEGRATION.md): các component đã dùng, adapter và helper chưa bật.

## Phạm vi tiếp theo

Garen giữ selection/bulk + Task Detail; Darius giữ native verification/review.
Codex chỉ chuẩn bị phiếu Qwen vòng 2 và đồng bộ Markdown trong worktree riêng.
Không sửa source, không chạy hay nhận PASS thay Darius, không ship tray/extension.
