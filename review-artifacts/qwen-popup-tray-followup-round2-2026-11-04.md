# Phiếu Qwen vòng 2 — xác minh khoảng trống popup và tray

Bạn là researcher/phản biện. Chỉ trả tài liệu; không code, patch hay sửa repo.
Không viết lại bản tổng quan popup/tray/extension vòng 1. Không làm selection,
bulk, Task Detail hoặc QA runtime: Garen và Darius đang phụ trách các việc đó.
Không mở nghiên cứu extension mới trước Windows 11 stable.

## Đọc trước

- [Phiếu gốc 23 câu](qwen-popup-tray-extension-research-2026-11-04.md).
- [Phản hồi vòng 1 của bạn](qwen-popup-tray-extension-response-2026-11-04.md).
- [Codex review và phần trùng/lạc hậu](codex-qwen-popup-tray-review-2026-11-04.md).
- [Tích hợp cino-ui hiện tại](../crates/gui/vendor/cino-ui/UDM-INTEGRATION.md).
- [Notes hiện tại](../note_for_agents.md), chỉ để tránh đụng phạm vi agent khác.

Nếu không đọc được nguồn repo, ghi UNAVAILABLE và yêu cầu đúng excerpt cần xem;
không giả định có quyền đọc D:\projects\slint-ui hoặc nội dung chưa được cung cấp.
Theme/Lang/AppearanceGroup/TextField đã tích hợp, không còn là candidate mới.
Giữ Rust + Slint 1.6 software renderer, no-registry/admin/services/telemetry.

## 8 câu cần trả lời bổ sung

1. **Sửa phát biểu vòng 1.** Trả bảng claim cũ → sửa → nguồn primary → tác động
   quyết định: registration ≠ Registry; tooltip ≠ notification; hyperlink linkUrl
   ≠ srcUrl; Chrome Windows native host registry requirement; EXE resource icon
   ≠ file association. Extension chỉ đính chính đoạn cũ, không thiết kế thêm.
2. **Tray khả thi với stack hiện có?** So sánh tối đa hai ứng viên: trực tiếp
   Windows API và một crate được pin phiên bản. Ghi MSRV, license, dependency
   features Windows, thread affinity, menu dependency, cách nhận event và đưa
   callback về Slint, lifetime/drop và Explorer restart. Đối chiếu Cargo.lock;
   không dùng docs latest để chứng minh API phiên bản đã pin. Chọn một khuyến
   nghị có điều kiện; không yêu cầu benchmark hoặc viết prototype.
3. **Message loop nào thực sự cần?** Phân biệt GUI runtime thứ hai, Win32 message
   pump trên UI thread, hidden-window/message thread chuyên dụng và dispatch về
   Slint. Với từng ứng viên, nêu docs/source bảo đảm gì, rủi ro deadlock/shutdown,
   CPU wakeup và điều chưa biết. Không tự biến “không runtime thứ hai” thành cấm
   mọi thread hoặc mọi message pump.
4. **Popup tối thiểu dùng API Slint 1.6 nào?** So inline confirmation với một
   dialog tái sử dụng; ghi exact API/version/source để xác nhận Escape, focus,
   hide và owner/DPI khả năng nào thực sự có. Không hứa owner/modal/multi-monitor
   khi chưa có bằng chứng. Đưa fallback nếu cino Dialog không nằm trong snapshot
   được truy cập; không audit lại các component đã tích hợp, không thêm window
   per task. Không tự queue task chỉ từ việc text được paste trước action Add.
5. **Tooltip/balloon/toast khác nhau ra sao?** So mục đích, activation, identity,
   registration, Registry, prerequisites và delivery limitations cho portable
   Windows 11. Giữ native toast deferred nếu chưa chứng minh được yêu cầu hiện
   tại; không coi tooltip là thông báo đẩy. Nêu fallback in-app/menu khi app ẩn.
6. **Vòng đời Close/Minimize/Exit và click tray.** Đưa một default đề xuất và một
   fallback: khi chưa tạo được tray phải không làm app mất đường truy cập; không
   suy ra đã có CLI --show/IPC. Tránh single-click toggle rồi double-click toggle
   lần nữa làm cửa sổ biến mất. Contract shutdown chỉ nêu kết quả cần bảo toàn,
   không sửa engine/DB ordering. Phân biệt proposal và quyết định đã được chủ dự
   án phê duyệt; không tự chọn thay người dùng.
7. **Accent icon giới hạn ở đâu?** Một bảng EXE resource / window / running
   taskbar / pinned shortcut / tray: API chính xác, cache/identity limits,
   ownership HICON và cleanup, DPI/high contrast fallback. Không thiết kế logo,
   không hứa dynamic accent cho pinned/Explorer, không animation/polling nền.
8. **Điểm nào còn cần chứng minh trước code?** Tối đa 6 acceptance cases chỉ dành
   cho popup/tray, ghi precondition/action/expected/evidence. Đây là ca tương lai,
   không giao lại test selection/detail đang do Darius làm và không nhận đã PASS.
   Nếu thiếu source helpers, liệt kê file/excerpt tối thiểu Codex cần cung cấp.

## Dạng trả lời

- Tối đa khoảng 1.500–2.000 từ, không lặp nguyên bản vòng 1.
- Bảng claim/evidence/version/status: DOC-VERIFIED / SOURCE-VERIFIED / INFERENCE /
  UNKNOWN; runtime luôn NOT RUN nếu bạn không thực sự chạy.
- Mỗi kết luận quan trọng có deep-link primary và ngày thực sự mở/kiểm tra.
  Không dùng danh mục URL “cần đối chiếu” làm bằng chứng hoàn tất nghiên cứu.
- Phân biệt registry persistence với process/window registration và no-admin.
- Không benchmark giả, không budget RAM/CPU tự đặt, không đề nghị đổi framework,
  engine, schema, helper runtime hoặc roadmap để giải quyết vấn đề chưa xác minh.
- Tối đa 3 quyết định cần Codex/chủ dự án chốt. Trả lời bằng tiếng Việt sạch.
