Dưới đây là bản nghiên cứu/phản biện cho phạm vi **popup download, tray icon/menu, browser extension** của UDM trên Windows 11 x64 stable, có tính đến thư viện `cino-ui0.1.0`. Không code, không patch, không đổi repository, không mở rộng roadmap. Không tự nới quy ước no-registry/no-admin/no-services.

Ngày lập danh mục nguồn: **2026-11-04**.  
Trạng thái chung: nhiều API/chính thức được nêu để đối chiếu; **chưa audit source `cino-ui`, chưa chạy test Windows 11, chưa benchmark** trong lượt này.

---

## 0. Kết luận nhanh

### Khuyến nghị cho Windows 11 stable

- **Popup xác nhận thêm link**: cần, nhưng chỉ khi có ambiguity hoặc rủi ro. Không mở popup cho mọi link từ CLI/extension/app local.
- **Cửa sổ tiến trình riêng per task**: không cần. Dùng bảng download chính + Task Detail Panel.
- **Thông báo hoàn tất/lỗi**: dùng in-app banner/tray tooltip. Tạm hoãn native toast vì có thể liên quan AUMID/shortcut/registration, chưa chắc tuân thủ no-registry.
- **Tray icon/menu**: cần cho companion. Ưu tiên tích hợp không second event loop, không registry, không admin, không services.
- **Browser extension**: chưa cần cho stable. Sau stable chỉ xét manual “Send to UDM”. Tự động intercept download nên hoãn.
- **Native Messaging**: có mâu thuẫn tiềm tàng với no-registry trên Windows/Chromium. Không mặc định chọn.
- **Loopback IPC**: khả thi hơn về no-registry nhưng phải mặc định tắt, opt-in, token, origin allow-list, idempotency, rate limit, bind loopback.
- **Cookie/Authorization/Referer tự động**: không hỗ trợ ở stable. Mặc định chỉ nhận URL.
- **`cino-ui0.1.0`**: có tiềm năng tái dùng, nhưng phải audit source và tương thích Slint 1.6 trước khi bật. Flyout đang thử nghiệm, chưa có phần Rust → không dùng cho stable. Không đổi logo Usagi sang logo app khác trong thư viện.

---

# 1. Tái dùng thư viện `cino-ui0.1.0`

## 1.1 Bối cảnh đã biết từ chủ dự án

- Đường dẫn: `D:\projects\slint-ui`
- Phiên bản: `cino-ui0.1.0`
- Nhắm Slint **1.18**
- UDM đang tích hợp snapshot phần UI qua entry tương thích **Slint 1.6**
- Chưa bật Rust helpers
- Flyout được README ghi là thử nghiệm, chưa có phần Rust
- Cần kiểm tra helper system-theme/tray có đọc registry, cần event loop, hoặc đăng ký hệ thống hay không
- Không tự bật helper chỉ vì có sẵn
- Không đề xuất đổi logo Usagi sang logo app khác trong thư viện

Trạng thái: **thông tin do chủ dự án cung cấp; chưa audit source trong lượt này**.

## 1.2 Bảng đánh giá tái dùng

| Thành phần `cino-ui` | Tiềm năng cho UDM | Rủi ro/điều kiện trước khi dùng | Khuyến nghị |
|---|---|---|---|
| Theme/Lang | Có thể dùng cho dark/light, EN/VI, accent token | Nhắm Slint 1.18; cần xác minh tương thích global/property của Slint 1.6; không được đọc/ghi registry ngoài ý muốn | Candidate, cần audit |
| AppearanceGroup | Có thể dùng cho Settings appearance | Có thể phụ thuộc component/API 1.18; cần kiểm tra layout min-width, DPI, focus | Candidate sau audit |
| TextField | Có thể dùng cho URL, filename, checksum input | Cần test tiếng Việt, dấu, IME, path dài, paste, keyboard, DPI | Candidate |
| Dialog | Có thể dùng cho confirmation/add link | Cần xác minh owner/modal/Escape/multi-monitor/taskbar; nếu chỉ là wrapper 1.18 thì chưa chắc chạy trên 1.6 | Candidate, chưa mặc định |
| ListSheet | Có thể dùng cho detail/menu/danh sách nhẹ | Cần kiểm tra virtualization, rebuild model, CPU idle | Candidate có điều kiện |
| Flyout | Có vẻ hợp cho popover/context menu | README ghi thử nghiệm, chưa có Rust part; không production-ready | **Không dùng cho stable** |
| tray/icon helper | Có thể giảm code Shell_NotifyIconW | Phải audit: registry, admin, COM, hidden window, message loop, TaskbarCreated, DPI, event loop bridge | Chỉ dùng nếu pass audit |
| Windows/window helpers | Có thể giúp maximize/DPI/owner/window state | Phải audit không admin/registry/service; không giả định xử lý đúng work area | Audit trước |
| system-theme helper | Có thể đồng bộ dark/light theo Windows | Có thể đọc registry/WinRT; nếu quy ước no-registry nghiêm thì xung đột | Không bật mặc định; cần quyết định sản phẩm |

## 1.3 Cách audit `cino-ui` trước khi bật helper

Không cần patch; chỉ đọc source và tìm các dấu hiệu sau:

- Registry: `RegOpenKey`, `RegQueryValue`, `RegSetValue`, `windows::Win32::System::Registry`, `winreg`, `dirs`, app-data assumptions.
- Admin/service: `ShellExecute` với `runas`, service control, scheduled task, firewall rule.
- Toast/AUMID: `SetCurrentProcessExplicitAppUserModelID`, shortcut creation, `IToastNotificationManager`, `ToastNotificationManager`.
- Tray: `Shell_NotifyIconW`, `WM_USER`, callback message, hidden window, `CreateWindowExW`, `DefWindowProc`, message pump.
- Event loop: thread riêng, `std::thread`, `tokio::spawn` blocking, winit event loop, Slint event loop plugin.
- Slint version: import/API chỉ có ở 1.18, property/type không tồn tại ở 1.6.
- Logo/asset: có tham chiếu icon/logo app khác không; không dùng thay logo Usagi.

Kết luận tạm: **ưu tiên tái dùng Theme/Lang, TextField, có thể Dialog/ListSheet sau audit; không dùng Flyout; không bật tray/system-theme helper cho tới khi xác minh no-registry và event-loop compatibility**.

---

# A. Popup download — chốt ngữ nghĩa trước

## A1. Ba loại popup và mức cần cho stable

| Loại | Ngữ nghĩa | Stable? | Khuyến nghị |
|---|---|---:|---|
| Hộp xác nhận thêm link | Xin người dùng quyết định trước khi tạo task | Có, có điều kiện | Chỉ hiện khi thiếu filename/destination, xung đột, URL đáng ngờ, hoặc policy yêu cầu confirm |
| Cửa sổ tiến trình task | Theo dõi một download đang chạy | Không | Dùng main table + Task Detail Panel |
| Thông báo hoàn tất/lỗi | Báo kết quả khi user không nhìn window | Có dạng in-app/tray | Tạm hoãn native toast |

### Flow tối thiểu không cướp focus

- **Người dùng paste trong UDM**:
  - Nếu URL hợp lệ, không xung đột: tạo task Queued, hiển thị banner nhỏ “Added to queue / Đã thêm vào hàng đợi”.
  - Nếu cần quyết định: hiện inline confirmation hoặc reusable dialog thuộc main window.
- **CLI**:
  - Không mở GUI popup.
  - Trả kết quả qua stdout/stderr/exit code.
  - Nếu thiếu tham số bắt buộc: fail fast.
- **Extension/app local**:
  - Mặc định không focus UDM.
  - Nếu payload hợp lệ và an toàn: queue silent.
  - Nếu cần confirm: không tự mở popup từ background; tạo thông báo trong app/tray hoặc trả lỗi cho extension.

### Đánh đổi

- Popup riêng: dễ hiểu nhưng tăng window object, focus complexity, DPI/owner issues.
- Inline panel: rẻ hơn, ít cướp focus, nhưng chiếm layout và cần responsive tốt.
- Native toast: đẹp hệ thống nhưng có thể kéo theo AUMID/shortcut/registration; không chắc no-registry.

---

## A2. Link từ paste/CLI/extension/app nên mở cửa sổ nào?

### Khuyến nghị

- **Paste trong UI**: inline confirmation hoặc reusable dialog.
- **CLI**: không popup.
- **Extension**: không popup mặc định; chỉ queue silent nếu hợp lệ.
- **App local qua IPC**: giống extension; phải auth, idempotency, không focus steal.

### State machine ngữ nghĩa, không phải patch

```text
Received
  → Validated
  → ConfirmationNeeded (tùy chọn)
  → Queued (đã persist bền vững)
  → Running
  → Paused / Retrying
  → Finalizing
  → Completed
  → Verified (nếu có checksum tham chiếu)
  → Failed / Blocked / Conflict / Missing
```

### Chống task trùng

- Mọi nguồn IPC/extension phải có `idempotency_key`.
- Coordinator duy nhất serialize việc tạo task.
- DB có ràng buộc unique cho active task theo khóa an toàn, ví dụ URL + destination + filename kỳ vọng, nhưng không normalize signed URL quá mức.
- Ack chỉ trả sau khi task đã persist.
- Retry cùng idempotency key phải trả cùng task ID, không tạo task mới.
- Task Completed/Failed có thể add lại, nhưng phải qua conflict check.

---

## A3. Popup xác nhận cần những trường nào?

| Trường | Bắt buộc? | Ghi chú |
|---|---:|---|
| URL | Có | Hiển thị rút gọn; signed URL phải mask query/token |
| Filename | Có, nhưng có thể suy luận | Từ URL, Content-Disposition sau khi được phép tải, hoặc user nhập |
| Destination | Có | Mặc định từ Settings; chỉ đổi khi user cho phép |
| Size | Không | Chỉ hiển thị nếu đã biết từ cache/response hợp lệ |
| Checksum | Không | Optional; nếu có phải chọn algorithm rõ |
| Start paused | Không | Tùy chọn nâng cao |
| Referer/headers | Không mặc định | Stable nên bỏ; chỉ sau này nếu có consent rất rõ |

### Probe trước khi user cho phép tải?

Khuyến nghị an toàn:

- Không tự động HEAD/GET probe chỉ để lấy size/filename trước khi user đồng ý, trừ khi:
  - user đã hành động rõ trong UI,
  - CLI/extension đã cấu hình auto-start,
  - có metadata cache hợp lệ từ phiên trước.
- Khi download bắt đầu, engine có thể học `Content-Length`, `Content-Range`, `Accept-Ranges`, `Content-Disposition`, effective URL.

### Xử lý ca đặc biệt

| Ca | Hành vi |
|---|---|
| URL hết hạn | Fail rõ: “Link có thể đã hết hạn. Vui lòng lấy liên kết mới.” Không retry mù nếu 401/403 rõ |
| Redirect | Theo policy HTTP client an toàn; lưu effective URL nếu cần nhưng mask sensitive query |
| Size chưa biết | Hiển thị “unknown / không xác định”; cập nhật khi có response headers |
| Signed URL | Không log full query; không hiển thị token; DB có thể cần full URL để tải nhưng UI/log phải redact |
| Content-Disposition đáng ngờ | Sanitize filename, chặn path traversal |
| POST/blob/data/DRM | Không hỗ trợ qua popup đơn giản; để browser xử lý hoặc từ chối rõ |

Nguồn liên quan: RFC 9110 §6.4.1 phân biệt nội dung response và semantics; cần đối chiếu thêm §13.1.5, §15.3.7, §15.5.17 cho resume/range.

---

## A4. Slint 1.6 có thể dùng Dialog/Window nào?

### So sánh phương án

| Phương án | Ưu | Nhược | Khuyến nghị |
|---|---|---|---|
| Inline panel trong main window | Rẻ, không cướp focus ngoài app, dễ bind theme/lang | Chiếm layout, cần responsive | Nên cho stable |
| Một reusable dialog/window | Kiểm soát focus/Escape tốt hơn inline, vẫn ít object | Cần reset state, owner/DPI/modal | Candidate nếu `cino-ui Dialog` hoặc Slint 1.6 xác minh được |
| Nhiều window per task/confirm | Linh hoạt | Tăng RAM/CPU, timer, focus, taskbar, khó bảo trì | Không cho stable |
| `PopupWindow` Slint | Hợp cho popover/menu nhẹ | Cần xác minh coordinate/owner/modal/DPI ở 1.6 | Prototype, chưa mặc định cho dialog phức tạp |
| Native Win32 dialog | Chuẩn hệ thống | Thêm dependency, event loop, không hợp triết lý Slint nhẹ | Hoãn |

### Yêu cầu hành vi

- Popup/confirmation phải:
  - thuộc owner là main window nếu main window đang mở;
  - không tự focus nếu được trigger từ background;
  - đóng bằng Escape;
  - không block engine khi ẩn/minimize;
  - clamp theo work area của monitor chứa owner;
  - hỗ trợ DPI 100/125/150/200% và multi-monitor.
- Nếu main window bị hide to tray:
  - transient popup nên đóng hoặc ẩn;
  - không để modal vô hình block engine;
  - pending confirmation nên ở trạng thái rõ trong task list, không biến mất im lặng.

### Trạng thái chưa xác minh

- Slint 1.6 có API `PopupWindow` phù hợp cho menu/dialog ở mức nào.
- `cino-ui Dialog` nhắm 1.18 có tương thích entry 1.6 không.
- Owner/modal/focus trap/Escape/multi-monitor behavior thực tế.

Nguồn đối chiếu: Slint 1.6 docs, `cino-ui` source. Trạng thái: **chưa xác minh chi tiết**.

---

## A5. Có cần cửa sổ tiến trình riêng khi đã có detail panel?

Không cần cho stable.

### Khuyến nghị hợp nhất

- Một task có một Task ID duy nhất.
- Main table hiển thị row tổng quan.
- Task Detail Panel hiển thị chi tiết khi row được chọn.
- Không tạo snapshot lịch sử không giới hạn.
- Speed chart chỉ chạy khi:
  - drawer đang mở,
  - window visible,
  - task đang active.
- Khi window minimized/hidden to tray:
  - ngừng chart animation,
  - giảm update state,
  - không nhân timer per task.

### Bound history

- Dùng ring buffer cho speed samples per task.
- Persist summary: total bytes, average speed, start/end time, error count.
- Không persist mọi sample vô hạn.
- Con số buffer cụ thể nên là điều kiện đo, không phải ngân sách mặc định.

---

## A6. Phân biệt Completed và checksum Verified

| Trạng thái | Nghĩa | EN microcopy | VI microcopy | Không được nói |
|---|---|---|---|---|
| Downloaded / Completed | Đã nhận đủ byte và finalize file | Downloaded | Đã tải xong | “An toàn”, “đã xác minh” |
| Verifying | Đang kiểm tra checksum | Verifying… | Đang kiểm tra… | — |
| Verified | Khớp checksum tham chiếu | Checksum verified | Đã khớp checksum | “Authentic” nếu chỉ có checksum |
| Checksum mismatch | Nội dung không khớp tham chiếu | Checksum mismatch | Không khớp checksum | “File an toàn” |
| File missing | File không còn ở đích | File not found | Không tìm thấy file | “Completed” đơn thuần |
| Destination conflict | Đích đã tồn tại/cần quyết định | Destination conflict | Xung đột nơi lưu | Tự overwrite im lặng |
| Retry | Đang thử lại | Retrying… | Đang thử lại… | Thành công |
| Blocked | Policy/lỗi bảo mật chặn | Blocked | Đã chặn | Lỗi network thông thường |

### Nguyên tắc

- Completed ≠ Verified.
- Checksum khớp chỉ chứng minh nội dung khớp giá trị tham chiếu, không chứng minh nguồn gốc đáng tin.
- Mismatch phải giữ file cách ly hoặc báo lỗi rõ, không tự xóa nếu chưa có policy.
- File missing sau completed là state riêng, không gộp vào Completed.

---

## A7. Toast native Windows có cần registry/AUMID/COM?

### Đánh giá

- Toast Windows thường gắn với App User Model ID, shell identity, shortcut, và trong một số cấu hình có thể liên quan registry.
- Có thể set AUMID cho process bằng API, nhưng hành vi activation/toast cho unpackaged portable app không nên giả định là ổn định hoặc no-registry.
- Với quy ước hiện tại: **no registry, no admin, no services, no scheduled tasks**, native toast không nên là phụ thuộc mặc định cho stable.

### Khuyến nghị

- Stable: **không dùng native toast**.
- Thay thế:
  - in-app transient banner,
  - tray tooltip cập nhật có giới hạn,
  - tray menu state,
  - badge icon nếu an toàn và không animation tốn kém.
- Sau stable: nếu muốn toast, cần:
  - xác minh tài liệu Microsoft hiện hành cho unpackaged app,
  - test portable không registry,
  - quyết định sản phẩm về AUMID/shortcut.

Nguồn đối chiếu: Microsoft AppUserModelID overview, toast/notification APIs. Trạng thái: **chưa xác minh đầy đủ path portable/no-registry trong lượt này**.

---

# B. Tray icon và menu

## B8. Shell_NotifyIconW vs crate Rust hiện hành vs `cino-ui` tray helper

| Tiêu chí | Trực tiếp `Shell_NotifyIconW` qua `windows-sys`/`windows` | Crate tray ứng viên, ví dụ `tray-icon` | `cino-ui` tray/icon helper |
|---|---|---|---|
| Dependency | Thấp, chỉ Windows API crate | Có thể kéo menu crate, platform crates, event helpers | Tùy source `cino-ui` |
| Kiểm soát message loop | Chủ động, nhưng phải tự xử lý hidden window/callback | Có thể đã xử lý, nhưng cần bridge với Slint/winit | Chưa audit |
| Rủi ro Slint integration | Phải đảm bảo không second event loop | Cần xác minh tương thích Slint 1.6 software renderer | Cần xác minh entry 1.6 |
| Explorer restart | Tự xử lý qua `TaskbarCreated` | Có thể có sẵn, cần xác minh | Chưa audit |
| Registry/admin/services | Không bắt buộc nếu làm đúng | Cần audit dependency behavior | Cần audit trực tiếp |
| Độ phức tạp code | Cao hơn | Thấp hơn lúc đầu | Có thể thấp nếu ổn định |
| Maintenance | Theo Microsoft API ổn định | Theo crate maintainer | Theo dự án `cino-ui` |

### Khuyến nghị

- Không mặc định thêm event loop thứ hai.
- Thứ tự đánh giá:
  1. `cino-ui` tray helper nếu audit pass: không registry/admin, không second event loop, tương thích Slint 1.6, xử lý Explorer restart.
  2. Crate tray pin version nếu dependency tree sạch và tích hợp event loop an toàn.
  3. Fallback trực tiếp `Shell_NotifyIconW` qua Windows API nếu hai phương án trên không đạt.
- Không chọn chỉ vì “có sẵn”. Phải kiểm tra version/MSRV, dependency tree, license, behavior runtime.

Cần xác minh:
- `cino-ui` tray helper có tạo hidden window/message loop riêng không.
- Có đọc/ghi registry không.
- Có yêu cầu COM/admin không.
- Có xử lý `TaskbarCreated` không.
- Có tương thích Slint 1.6 entry hiện tại không.

---

## B9. Xử lý vòng đời tray trên Windows 11

| Sự kiện | Hành vi khuyến nghị | Có cần registry? | Ghi chú |
|---|---|---:|---|
| Explorer restart | Lắng nghe `TaskbarCreated` qua `RegisterWindowMessageW`, re-add icon/menu | Không | Cần test kill Explorer |
| Icon bị ẩn trong overflow | Không ép user; tooltip/menu vẫn hoạt động khi user mở overflow | Không | Có thể hướng dẫn nhẹ trong About/Settings, không nag |
| Sleep/wake | Refresh icon/state khi resume; không beacon nền | Không | Cần test laptop |
| DPI change | Dùng bộ icon nhiều kích thước; cập nhật nếu shell yêu cầu | Không | Cần xác minh Slint/Windows tray scaling |
| Session lock | App có thể tiếp tục chạy; tray không truy cập được. Khi unlock, reconcile state | Không | Cần quyết định policy: tiếp tục tải hay pause khi lock |
| App crash | Startup reconciliation dọn temp/DB/state; tạo lại tray nếu GUI khởi động | Không | Không dựa vào cleanup tray lúc crash |
| Tray icon creation fail | Không crash app; fallback giữ window hoặc báo lỗi trong log/UI | Không | Quan trọng cho portable |

Nguồn: Microsoft `Shell_NotifyIconW`, `RegisterWindowMessageW`. Trạng thái: API chính thức; behavior tích hợp Slint chưa xác minh.

---

## B10. Menu tray EN/VI tối thiểu

| EN | VI | Enable rule |
|---|---|---|
| Show UDM / Hide UDM | Hiện UDM / Ẩn UDM | Luôn bật; label phụ thuộc state |
| Add URL… | Thêm liên kết… | Bật khi có thể mở UI/dialog |
| Pause all | Tạm dừng tất cả | Bật khi có task Running |
| Resume all | Tiếp tục tất cả | Bật khi có task Paused/Queued bị hold |
| Exit | Thoát | Luôn bật |

### Phân biệt Close, Minimize, Exit

| Hành động | Nghĩa đề xuất | Ghi chú |
|---|---|---|
| Close window | Ẩn window hoặc thoát tùy policy chưa chốt | Đây là quyết định sản phẩm còn mở |
| Minimize | Thu nhỏ thường hoặc hide to tray tùy policy chưa chốt | Không tự chốt mặc định |
| Exit | Graceful shutdown | Phải flush/sync/commit trước khi thoát |

### Exit an toàn

Thứ tự ngữ nghĩa:

1. Ng接受 thêm task mới.
2. Signal workers pause.
3. Chờ timeout ngắn cho request kết thúc hoặc hủy an toàn.
4. Flush BufWriter/file buffers.
5. Sync dữ liệu quan trọng đã checkpoint.
6. Commit DB state nhất quán.
7. Đóng handle.
8. Remove tray icon.
9. Terminate process.

Nếu đang có downloads:
- Phương án A: xác nhận một lần “Đang có X tải. Thoát sẽ tạm dừng?”
- Phương án B: pause và thoát im lặng.
- Phương án C: block exit cho đến khi user chọn.

Vì triết lý zero nagging, phương án B có thể hợp lý nếu tiến độ được bảo toàn. Nhưng đây là **quyết định sản phẩm cần chốt**, không tự áp đặt.

Nguồn liên quan: Microsoft `FlushFileBuffers` cho语义 flush/sync; redb durability cho DB commit.

---

## B11. Quy tắc click và keyboard

| Tương tác | Khuyến nghị |
|---|---|
| Left click | Show/restore main window hoặc toggle hide/show. Không nên mở menu |
| Double click | Cùng nghĩa left click; tránh hành vi khác gây nhầm |
| Right click | Mở tray menu |
| Menu focus | Khi menu mở, Escape đóng; Enter kích hoạt item được focus |
| Keyboard | Tray icon accessibility hạn chế; cung cấp shortcut trong app nếu cần, nhưng không registry/global hotkey mặc định |
| Icon chưa tạo được | App vẫn chạy; nếu GUI đang ẩn, cần cơ chế restore an toàn, ví dụ CLI `--show` hoặc restart app |
| Shell không còn hoạt động | Không crash; log lỗi và giữ engine/window state phù hợp |

---

## B12. Bộ icon tray/taskbar/window

### Kích thước đề xuất

- Source vector: SVG.
- Export PNG: 16, 20, 24, 32, 40, 48, 64, 128, 256 px.
- ICO chứa nhiều size: 16, 24, 32, 48, 64, 128, 256.
- Tray ưu tiên rõ ở 16 px và 24 px.
- High DPI: cung cấp variant hoặc để shell scale từ set size lớn; cần test 100/125/150/200%.

### Trạng thái icon

| Trạng thái | Stable | Ghi chú |
|---|---:|---|
| Idle/default | Có | Silhouette thỏ rõ |
| Active/downloading | Tùy chọn | Có thể thêm dot/progress nhẹ, nhưng tránh animation |
| Paused | Tùy chọn | Hữu ích nhưng tăng复杂度 |
| Error | Tùy chọn | Nên có sau stable nếu không gây polling |
| Light/dark/high contrast | Có | Cần monochrome variant |

### Khuyến nghị

- Stable: icon tĩnh + tooltip/menu thể hiện state.
- State overlay chỉ thêm khi đo thấy không tăng idle CPU và không gây nhầm.
- Tránh animation nền.
- 16 px phải đọc được: nét đậm, ít chi tiết, silhouette tai thỏ/mũi tên xuống rõ.
- Không dùng logo app khác trong `cino-ui` thay logo Usagi.

---

## B13. Accent có nên đổi màu tray/taskbar/window icon?

### Thực tế Windows 11

| Bề mặt | Khả năng cập nhật runtime | Rủi ro/giới hạn |
|---|---:|---|
| Tray icon | Có thể update qua `Shell_NotifyIconW` modify | Phụ thuộc shell, DPI, theme |
| Window icon | Có thể set qua window API/Slint nếu hỗ trợ | Alt+Tab/thumbnail có thể cache |
| Taskbar running instance | Có thể theo window icon | Không đảm bảo đồng bộ mọi build |
| Pinned shortcut | Khó cập nhật live | Icon cache, shortcut, có thể cần registry/shell action |
| Explorer file icon | Không liên trực tiếp app runtime | Cần shell registration, tránh |

### Khuyến nghị

- Accent động chỉ nên áp dụng cho **tray icon và window icon** nếu test đạt.
- Không hứa đổi màu pinned taskbar/shortcut.
- Fallback: logo tĩnh trung tính cho pinned shortcut; accent chỉ trong app/tray.
- Không poll system accent liên tục. Chỉ cập nhật khi user đổi settings hoặc system event được hỗ trợ an toàn.
- High contrast: dùng monochrome, không phụ thuộc accent.

---

## B14. Đo idle CPU/RAM cho tray/window/active downloads

### Scenario cần đo

1. Window mở, 0 task.
2. Window minimized, 0 task.
3. Hidden to tray, 0 task.
4. Tray menu mở, 0 task.
5. Active 1 task.
6. Active 5/20 tasks.
7. Detail drawer mở/đóng.
8. Explorer restart.
9. Sleep/wake.
10. DPI change.

### Counter/công cụ

| Mục | Nguồn đo |
|---|---|
| RAM private | `Process\Private Bytes` |
| RAM resident private | `Process\Working Set - Private` |
| CPU process | `Process\% Processor Time`, chuẩn hóa theo logical CPU |
| Handle/thread | `Process\Handle Count`, `Process\Thread Count` |
| Logical I/O | `Process\IO Data Bytes/sec`, `IO Read/Write Operations/sec` |
| Physical disk | `PhysicalDisk\Disk Bytes/sec`, cần ETW để attribute chính xác |
| Wakeup/context | ETW hoặc proxy bằng context switch; không giả định mọi counter process khả dụng |

Công cụ:
- Windows Performance Recorder/WPA cho trace sâu.
- PowerShell `Get-Counter` cho smoke test.
- Sysinternals Process Explorer/VMMap để đối chiếu.

Quy trình:
- raw samples 1 giây,
- 5–10 lần chạy cho mô tả,
- ghi OS build, power plan, resolution, DPI, storage, network local server,
- không suy WAN từ localhost,
- không đặt budget từ số giả thuyết.

---

# C. Extension — nghiên cứu lựa chọn, chưa mặc định ship trước stable

## C15. Cần extension ngay cho stable hay menu Send to UDM đủ cho đợt sau?

### Khuyến nghị

- Stable: **không cần extension**.
- Sau stable: manual “Send to UDM” qua browser extension là bước hợp lý.
- Tự động intercept downloads: hoãn, chỉ khi có nhu cầu rõ và threat model được chấp thuận.

### So sánh

| Phương án | Quyền tối thiểu | Ưu | Nhược | Rủi ro |
|---|---|---|---|---|
| Copy/paste thủ công | Không | An toàn nhất, không extension | Phiền | Thấp |
| CLI `udm add <url>` | Không | Scriptable, không focus | User phải biết CLI | Thấp |
| Extension manual context menu | `contextMenus`, có thể `activeTab` nếu cần page URL | Một cú click, ít quyền | Vẫn cần extension/install | Trung bình thấp |
| Extension auto intercept | `downloads`, có thể host permissions/webRequest/declarativeNetRequest | Tiện | Quyền lớn, dễ break browser flow | Cao hơn |
| Native Messaging | `nativeMessaging` + host registration | Channel do browser quản lý | Windows registration có thể cần registry | Xung đột no-registry |
| Loopback HTTP | Host permission cho `127.0.0.1`/`localhost` | Không registry | Phải tự bảo mật, port/token/origin | Trung bình nếu làm chặt |

---

## C16. Chromium MV3 và Firefox yêu cầu gì?

### Chrome/Edge MV3

| Nhu cầu | API/permission | Ghi chú |
|---|---|---|
| Service worker nền | MV3 service worker | Ephemeral, không giả định persistent background |
| Context menu “Send to UDM” | `contextMenus` | User gesture mở menu |
| Lấy link URL từ menu | `menus.onClicked` data, ví dụ `srcUrl` | Có thể không cần host permission nếu chỉ lấy link được click; cần xác minh |
| Lấy page URL/referer | `tabs` hoặc `activeTab` | `activeTab` ít quyền hơn, theo gesture |
| Tự động theo dõi download | `downloads` | Quyền nhạy cảm, hoãn |
| Chặn/sửa request | `declarativeNetRequest` trong MV3; `webRequestBlocking` không còn như cũ | Không áp máy móc từ MV2 |
| Native Messaging | `nativeMessaging` + native host manifest | Registration platform-specific |
| Loopback HTTP | host permission cho `http://127.0.0.1/*` hoặc `http://localhost/*` | Cần test CORS/preflight/Origin/Private Network Access |

### Firefox WebExtensions/MV3

| Nhu cầu | API/permission | Ghi chú |
|---|---|---|
| Background/service worker | Tùy phiên bản và manifest policy | Không copy nguyên assumption Chrome |
| Context menu | `contextMenus` | Tương tự nhưng cần test |
| Downloads | `downloads` | Quyền nhạy cảm |
| webRequest | Firefox có thể hỗ trợ khác Chrome | Không giả định blocking capability giống MV3 Chrome |
| Native Messaging | `nativeMessaging`, `runtime.sendNativeMessage` | Manifest/location khác Chrome |
| Loopback HTTP | host permission localhost | Cần test Origin/CSP |

### Nguyên tắc quyền tối thiểu

- Manual send: chỉ `contextMenus`; thêm `activeTab` chỉ nếu thật sự cần page URL.
- Không xin `history`, `browsingData`, toàn bộ host permissions, `downloads` nếu không auto intercept.
- Không thu cookie/profile mặc định.

Nguồn: Chrome for Developers, MDN WebExtensions. Trạng thái: cần xác minh phiên bản browser cụ thể khi triển khai.

---

## C17. Native Messaging vs loopback IPC

| Tiêu chí | Native Messaging | Loopback HTTP/WS | Named pipe/local IPC thuần |
|---|---|---|---|
| Registration | Thường cần native host manifest; trên Windows có thể dùng registry | Không cần registry nếu app tự listen | Có thể không registry, nhưng browser không kết nối trực tiếp nếu không có native host |
| Portable setup | Khó nếu registry bị cấm | Dễ hơn: bật trong app, pairing | Khó cho extension nếu không native bridge |
| Authentication | Browser launch host; host có thể kiểm tra extension ID/parent process ở mức nhất định | Token + Origin allow-list | Phụ thuộc OS ACL; browser side phức tạp |
| Website attack surface | Thấp hơn nếu host chỉ nhận từ browser | Cao hơn nếu port/token yếu | Thấp nếu OS ACL tốt, nhưng extension không dùng trực tiếp |
| DNS rebinding | Không liên quan trực tiếp | Phải chống bằng bind loopback, Host/Origin validation | Không liên quan |
| No-registry conflict | Có nguy cơ | Không, nếu tránh service/registry | Không, nhưng khó tích hợp browser |
| Stability | Phụ thuộc browser host lifecycle | Phụ thuộc app listener | Phụ thuộc OS |

### Kết luận

- Nếu giữ nghiêm no-registry: **Native Messaging không nên là mặc định**.
- Loopback HTTP là phương án khả thi hơn cho post-stable, nhưng phải opt-in và security rất chặt.
- Nếu dự án chấp nhận ngoại lệ registry cho extension host, Native Messaging có thể an toàn hơn về network attack surface. Đây là mâu thuẫn cần chủ dự án/Codex chốt.

---

## C18. Nếu cần localhost listener: thiết kế an toàn tối thiểu

### Khởi động/tắt

- Listener mặc định **tắt**.
- Chỉ bật khi user vào Settings → Browser integration → Enable.
- Tắt khi:
  - user disable,
  - app Exit,
  - session kết thúc,
  - lỗi security không recover được.
- Không scheduled task, không service, không background beacon.

### Bind address

- Chỉ bind loopback:
  - `127.0.0.1`,
  - có thể `::1` nếu test an toàn.
- Không bind `0.0.0.0`.
- Không mở firewall inbound.

### Pairing/token

- Sinh random port ephemeral và random token khi bật.
- Hiển thị port/token trong UI để user cấu hình extension, hoặc pairing qua clipboard/mã ngắn.
- Token lưu local trong DB/config portable; không log full token.
- Cho phép rotate/revoke.
- Constant-time compare.

### Xác thực request

- Require custom header token.
- Validate `Origin` chỉ cho extension IDs được allow-list.
- Validate `Host` là `localhost`, `127.0.0.1`, hoặc `[::1]` để giảm DNS rebinding.
- Reject request từ website dù chúng có thể fetch tới loopback.
- Không dùng cookie session trình duyệt.

### Giới hạn

- Payload max nhỏ, chỉ JSON metadata.
- Rate limit per token/IP loopback.
- Connection limit thấp.
- Idle timeout, request timeout.
- Schema version rõ.
- Idempotency key bắt buộc.
- Duplicate/retry trả về task hiện có, không tạo mới.

### Threat model

- Bảo vệ chống website độc hại và extension chưa được allow-list.
- Không chống local malware đã có quyền đọc bộ nhớ/user profile. Cần nói rõ giới hạn.

---

## C19. Cookie/Authorization/Referer nên xử lý thế nào?

### Khuyến nghị stable

- Mặc định chỉ gửi URL.
- Không thu toàn bộ cookie profile.
- Không tự động lấy Authorization/Referer từ browser.
- Không lưu credential trong log.

### Nếu sau này cần authenticated download

Chỉ chấp nhận khi có:
- explicit consent theo task,
- nhập/copy header tạm thời,
- redact log/DB,
- xóa sau khi task kết thúc hoặc user revoke,
- không sync cloud,
- không telemetry.

Nhưng phương án này phức tạp và rủi ro. Khuyến nghị: **không hỗ trợ ở stable**; để browser xử lý download cần session.

---

## C20. Chặn SSRF/path/command injection từ extension

| Rủi ro | Control |
|---|---|
| URL scheme độc hại | Chỉ HTTP/HTTPS; reject file, ftp, data, blob, javascript, protocol lạ |
| Private network abuse | Mặc định chặn private/loopback/link-local từ extension; chỉ cho phép nếu user bật “allow local/private downloads” và action rõ ràng |
| Path traversal | Filename/path do engine sanitize; không nhận absolute path tùy ý từ extension |
| Command injection | Không bao giờ pass URL/filename vào shell; chỉ API/HTTP client |
| Redirect tới internal | Policy redirect: chặn hoặc yêu cầu consent nếu nhảy vào private range |
| Signed URL leak | Redact query trong UI/log; không ghi full token vào diagnostic |
| Oversized payload | Giới hạn JSON body, URL length, header count |
| Replay | Idempotency key + nonce/timestamp nếu cần |

Website không được âm thầm điều khiển app tải file từ localhost/private network.

---

## C21. Những ca extension phải từ chối hoặc để browser xử lý

| Ca | Hành vi khuyến nghị |
|---|---|
| UDM chưa chạy | Extension báo lỗi “UDM không khả dụng”; không cancel browser download |
| Browser download đã bắt đầu | Không tự cancel trừ khi user đã bật auto-intercept và UDM đã ack bền vững |
| Signed URL còn hiệu lực | Có thể nhận URL, nhưng mask sensitive data |
| Signed URL hết hạn | Fail rõ, không retry mù |
| POST download | Không hỗ trợ mặc định; để browser |
| blob:/data: URL | Không hỗ trợ; để browser |
| DRM/stream cần session | Không hỗ trợ; để browser |
| Cần cookie/login | Không hỗ trợ mặc định |
| URL private/internal | Chặn mặc định; chỉ opt-in rõ |
| File đã tồn tại xung đột | Tạo task state Blocked/Conflict, không overwrite im lặng |

Nguyên tắc: **không cancel browser trước khi UDM persist task và ack thành công**.

---

## C22. Ack bền vững, task ID/idempotency-key, retry

### Flow an toàn

1. Extension tạo `idempotency_key` duy nhất cho payload.
2. Gửi URL + metadata tối thiểu + key + token.
3. UDM validate.
4. UDM persist task vào redb ở trạng thái Queued/Pending.
5. Sau DB commit thành công, trả ack kèm `task_id`.
6. Extension retry cùng key → UDM trả cùng `task_id`, không tạo duplicate.
7. Nếu ack mất, extension retry; dedupe bằng key.
8. Nếu UDM crash sau commit, startup reconciliation thấy task Queued và tiếp tục theo policy.

### Không được

- Trả ack trước khi DB commit.
- Tạo task trong memory rồi ack.
- Dùng timestamp đơn thuần làm idempotency.
- Cho extension gửi filename absolute path không kiểm soát.

---

## C23. Store review/distribution/update extension

- Extension store cần developer account, review, permissions disclosure, privacy policy.
- Update extension do browser/store quản lý, tách khỏi desktop UDM.
- Không vì extension mà thêm updater cho desktop.
- Cần schema version để extension cũ/new tương thích với listener.
- Nếu desktop thay đổi API, extension phải degrade gracefully.

---

# D. Đầu ra mong muốn

## D1. Bảng quyết định

| Hạng mục | Stable Windows 11 | Sau stable | Chưa nên làm | Lý do / đánh đổi |
|---|---:|---:|---:|---|
| Popup xác nhận thêm link | Có, tối giản | Mở rộng UX | Không | Tránh cướp focus; chỉ hiện khi cần quyết định |
| Popup cho mọi link CLI/extension | Không | Tùy policy | Không | Gây phiền, xung đột “zero nagging” |
| Cửa sổ tiến trình riêng per task | Không | Có thể tùy chọn | Không | Tăng RAM/CPU/timer, khó quản lý focus |
| Task Detail Panel trong main window | Có | Nâng cao chart/segment | Không | Hợp nhất ngữ cảnh, giảm cửa sổ rác |
| Thông báo hoàn tất/lỗi trong app | Có | Richer notification | Không | Tuân thủ no-registry, không cướp focus |
| Native toast Windows | Không | Sau khi xác minh | Không | Có thể cần AUMID/shortcut/registry; chưa chắc portable |
| Tray icon cơ bản | Có | State icon nâng cao | Không | Companion cần điểm truy cập khi ẩn |
| Tray menu EN/VI tối thiểu | Có | Thêm actions | Không | Đủ điều khiển cơ bản, ít phụ thuộc |
| Explorer restart handling | Có | Nâng cao | Không | Shell có thể restart; cần khôi phục icon |
| Accent động cho tray/window | Tùy chọn sau test | Có | Không hứa taskbar pinned | Runtime update có giới hạn shell/icon cache |
| Reuse `cino-ui` Theme/Lang/TextField | Có điều kiện | Đẩy mạnh sau audit | Không bật mù | Cần tương thích Slint 1.6 và no-registry |
| Reuse `cino-ui` Flyout | Không | Sau khi có Rust part/ổn định | Không | Thử nghiệm, chưa production-ready |
| Reuse `cino-ui` tray/system helpers | Chỉ sau audit | Có | Không tự bật | Có thể registry/event loop/version mismatch |
| Browser extension manual send | Không bắt buộc | Nên xét | Không | Stable chưa cần; giảm surface attack |
| Browser extension auto intercept | Không | Chỉ khi có nhu cầu rõ | Không | Quyền lớn, rủi ro privacy/SSRF/stability |
| Native Messaging | Không mặc định | Nếu chấp nhận registry exception | Không | Xung đột no-registry trên Windows |
| Loopback HTTP listener | Không mặc định | Sau stable, opt-in | Không | Không registry nhưng cần security rất chặt |
| Cookie/Auth/Referer tự động | Không | Chỉ khi có consent rõ | Không | Rò rỉ credentials, phức tạp bảo mật |
| Updater cho extension/desktop | Không | Tách riêng | Không | Không mở rộng roadmap stable |

---

## D2. Flow UX EN/VI cho popup và tray

### Add link từ UI

EN:
1. User pastes URL.
2. UDM validates URL.
3. If clear: task added, banner “Added to queue”.
4. If conflict/missing info: inline confirmation appears.
5. User confirms/cancels.
6. Detail panel can show task progress.

VI:
1. Người dùng dán liên kết.
2. UDM kiểm tra liên kết.
3. Nếu hợp lệ: task được thêm, banner “Đã thêm vào hàng đợi”.
4. Nếu xung đột/thiếu thông tin: bảng xác nhận hiện trong cửa sổ.
5. Người dùng xác nhận hoặc hủy.
6. Panel chi tiết hiển thị tiến trình.

### Add link từ CLI/extension

EN:
1. Request received.
2. Validate auth/schema if IPC.
3. Deduplicate.
4. Persist task.
5. Return task ID/ack.
6. No focus steal.
7. Tray tooltip/in-app banner optional.

VI:
1. Nhận yêu cầu.
2. Xác thực/kiểm tra định dạng nếu qua IPC.
3. Khử trùng lặp.
4. Lưu task bền vững.
5. Trả task ID/ack.
6. Không cướp focus.
7. Tooltip tray/banner trong app tùy chọn.

### Tray

EN:
- Left click: show/hide or restore.
- Right click: menu.
- Menu: Show/Hide, Add URL, Pause all, Resume all, Exit.
- Exit: pause, flush, sync, commit, close.

VI:
- Click trái: hiện/ẩn hoặc khôi phục.
- Click phải: menu.
- Menu: Hiện/Ẩn, Thêm liên kết, Tạm dừng tất cả, Tiếp tục tất cả, Thoát.
- Thoát: tạm dừng, flush, sync, commit, đóng.

### Trạng thái lỗi/cancel/focus

| Tình huống | Hành vi |
|---|---|
| User Escape popup | Hủy xác nhận, không tạo task |
| URL invalid | Báo lỗi inline, không queue |
| Destination conflict | Yêu cầu chọn Rename/Overwrite/Skip/Cancel |
| File missing sau completed | State Missing, không báo Verified |
| Checksum mismatch | State Failed/Quarantined, báo rõ không khớp |
| Extension send khi UDM tắt | Extension báo không khả dụng, không cancel browser |
| IPC token sai | Reject 401/403, không tạo task, log redacted |
| Focus từ background | Không tự focus; chỉ notification nhẹ |

---

## D3. Trust boundary cho extension ↔ app

```text
[Website]
   |  không được trực tiếp điều khiển UDM
   v
[Browser Extension sandbox]
   |  user gesture / allow-listed origin / token
   v
[Transport: Native Messaging hoặc Loopback HTTP]
   |  schema validation, idempotency, rate limit
   v
[UDM Local Listener / CLI入口]
   |  persist before ack
   v
[UDM Engine]
   |  HTTP client policy, sanitizer, checksum
   v
[Filesystem / Network]
```

### Threats chính

| Threat | Mitigation |
|---|---|
| Malicious website gọi localhost | Origin/Host validation, token, default off |
| Extension độc hại | Allow-list extension ID, minimal permissions, user install |
| Replay/duplicate | Idempotency key, dedupe active tasks |
| SSRF | Scheme/private network policy, redirect limits |
| Path traversal | Engine-controlled filename/path |
| Credential leak | No cookies/auth by default, redact logs |
| Local malware | Giới hạn: token không chống malware đầy đủ quyền user |
| Explorer/shell restart | Tray reconciliation |
| Browser download race | Không cancel browser trước khi ack bền vững |

---

## D4. Danh sách API/crate đã xác minh, chưa xác minh, mâu thuẫn no-registry

### Đã có trong tài liệu/KB được cung cấp

| Nguồn | Trạng thái |
|---|---|
| Microsoft `FlushFileBuffers` | Đã có nội dung KB; phân biệt flush buffer OS, không tự đảm bảo physical media trong mọi phần cứng |
| RFC 9110 §6.4.1 Content Semantics | Đã có KB; dùng để phân biệt nội dung response, không tự suy integrity/authenticity |
| RFC 7838 Alt-Svc | Đã có KB; không trực tiếp cho extension, nhưng liên quan network origin/authority nếu sau này mở rộng HTTP |

### Tham chiếu chính thức cần dùng, chưa xác minh chi tiết trong lượt này

| API/tài liệu | Mục đích | Trạng thái |
|---|---|---|
| Microsoft `Shell_NotifyIconW` | Tray icon add/modify/delete | Cần xác minh behavior Slint/hidden window |
| Microsoft `RegisterWindowMessageW` | `TaskbarCreated` | Cần test Explorer restart |
| Microsoft AppUserModelID overview | Toast/taskbar identity | Có thể liên quan registry/shortcut |
| Microsoft toast/notification APIs | Thông báo native | Chưa chắc no-registry cho unpackaged |
| Slint 1.6 docs: Window, PopupWindow, globals, event loop | UI popup/tray integration | Cần xác minh API chính xác |
| `tray-icon` crate docs.rs | Tray candidate | Cần pin version/MSRV/dependency tree |
| Chrome MV3 docs: service worker, contextMenus, downloads, nativeMessaging, permissions | Extension | Cần test browser version cụ thể |
| MDN Firefox WebExtensions: downloads, native messaging, permissions | Extension | Không copy Chrome assumptions |
| `cino-ui0.1.0` source/README | Reuse UI/tray/theme | Chưa audit source trong lượt này |

### Mâu thuẫn no-registry

| Hạng mục | Mâu thuẫn | Cách giữ quy ước trước |
|---|---|---|
| Native Messaging host | Windows registration có thể cần registry | Không mặc định; chỉ nếu chủ dự án chấp nhận ngoại lệ |
| Native toast | Có thể cần AUMID/shortcut/shell registration | Dùng in-app/tray notification |
| Installer | Có thể cần registry uninstall/file association | Tách quyết định installer; runtime giữ no-registry |
| System theme/accent detection | Đọc registry có thể vi phạm “no registry” nếu hiểu nghiêm | Dùng manual toggle hoặc WinRT nếu được chấp thuận |
| Global hotkey/show from tray | Có thể cần registration | Không dùng mặc định |
| Browser protocol handler | Custom URL scheme thường cần registry | Không dùng; dùng extension/CLI |
| `cino-ui` helpers | Chưa rõ có registry/event loop | Audit trước; không tự bật |

---

## D5. Ma trận test Windows 11

| Test | Cách tái hiện | Bằng chứng cần thu | Kỳ vọng |
|---|---|---|---|
| Portable, no admin | Chạy từ thư mục user, không installer | Log, Process Explorer, registry monitor bên ngoài | Không ghi registry/services/scheduled tasks |
| App chưa chạy, extension send | Mở extension khi UDM tắt | Screenshot extension error, network trace | Không cancel browser, báo UDM không khả dụng |
| Explorer restart | Task Manager kill `explorer.exe`, chờ restart | Tray icon trước/sau, log `TaskbarCreated` | Icon/menu khôi phục, không crash |
| High DPI multi-monitor | Kéo window sang monitor 125/150/200%, maximize | Screenshots, popup position | Popup không tràn, clamp work area |
| Nhiều task active | 20 tasks local server | CPU/RAM/handles/threads raw samples | Không timer explosion, idle không regressed |
| IPC giả mạo | curl từ website localhost với Origin sai/token sai | HTTP logs, reject reason | Reject, không tạo task |
| DNS rebinding | Host name giải về 127.0.0.1, Origin không allow-list | Request headers, reject log | Reject |
| Duplicate extension payload | Gửi cùng idempotency key 2 lần | DB task count, ack task ID | Một task duy nhất |
| Extension worker restart | Reload extension, gửi lại payload | Extension logs, UDM DB | Retry an toàn, không duplicate |
| Mất mạng giữa download | Disable network/local server stop | Task state, `.part`, DB checkpoint | Resume/fail an toàn, không completed thiếu byte |
| Exit khi đang tải | Bấm Exit khi 1 task running | DB state, file `.part`, log flush/sync | Tiến độ persisted, không mất checkpoint |
| File missing sau completed | Xóa file ngoài UDM | UI state, verify attempt | Báo Missing, không Verified |
| Checksum mismatch | Sửa file local cùng size | Verify result | Fail rõ, không báo an toàn |
| Tray icon overflow | Kéo icon vào overflow, click menu | Screenshots | Menu hoạt động, không cần ép pin |
| Sleep/wake | Sleep laptop, wake | Tray state, downloads | Icon/state reconcile, không crash |
| `cino-ui` helper audit | Đọc source, chạy static check | Danh sách registry/event loop/Admin API | Không vi phạm quy ước trước khi bật |

---

## D6. Tối đa 5 quyết định thực sự cần người dùng/chủ dự án chốt

1. **Có chấp nhận ngoại lệ registry cho Native Messaging, native toast, hoặc system theme detection không?**  
   Khuyến nghị nghiên cứu: không cho stable; giữ no-registry và dùng manual/in-app/tray.

2. **Close window, Minimize và Exit nên ánh xạ thế nào?**  
   Đặc biệt: Close có hide-to-tray mặc định không? Exit khi đang download thì xác nhận một lần, pause im lặng, hay block exit?

3. **Popup xác nhận add link dùng inline panel hay reusable dialog?**  
   Khuyến nghị: inline/reusable, không per-task window, không focus steal từ background.

4. **Browser transport sau stable chọn gì?**  
   Loopback HTTP opt-in không registry, Native Messaging nếu chấp nhận registry exception, hay chưa làm extension.

5. **Có bật helper `cino-ui` cho tray/system theme ngay không?**  
   Khuyến nghị: chỉ bật sau audit source và test Slint 1.6 compatibility; không dùng Flyout; không đổi logo Usagi sang logo app khác.

---

# Nguồn tham khảo chính

Ngày kiểm tra danh mục: **2026-11-04**. Một số mục chỉ là nguồn chính thức cần đối chiếu; trạng thái xác minh được ghi rõ.

## Microsoft / Windows

- `FlushFileBuffers`  
  `https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-flushfilebuffers`  
  Trạng thái: có nội dung trong KB được cung cấp.

- `Shell_NotifyIconW`  
  `https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-shell_notifyiconw`  
  Trạng thái: API chính thức; chưa test runtime Slint trong lượt này.

- `RegisterWindowMessageW`  
  `https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerwindowmessagew`  
  Trạng thái: cần dùng cho `TaskbarCreated`; chưa test Explorer restart.

- `SetCurrentProcessExplicitAppUserModelID`  
  `https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-setcurrentprocessexplicitappusermodelid`  
  Trạng thái: liên quan taskbar/toast identity; cần xem có kéo theo registry/shortcut không.

- Application User Model ID overview  
  `https://learn.microsoft.com/en-us/windows/win32/appmodel/application-user-model-id-overview`  
  Trạng thái: cần xác minh yêu cầu cho unpackaged app.

- DPI Awareness Context  
  `https://learn.microsoft.com/en-us/windows/win32/hidpi/dpi-awareness-context`  
  Trạng thái: cần cho popup/tray multi-monitor.

## RFC / standards

- RFC 9110, Section 6.4.1 Content Semantics  
  `https://www.rfc-editor.org/rfc/rfc9110.html#section-6.4.1`  
  Trạng thái: có trong KB; dùng phân biệt nội dung response, không tự suy authenticity.

- RFC 9110, Section 13.1.5 If-Range  
  `https://www.rfc-editor.org/rfc/rfc9110.html#section-13.1.5`  
  Trạng thái: URL được cung cấp; nội dung chi tiết cần đối chiếu bản đầy đủ trước khi dùng làm đặc tả.

- RFC 7838, HTTP Alternative Services  
  `https://www.rfc-editor.org/rfc/rfc7838.html`  
  Trạng thái: có trong KB; không trực tiếp cho extension nhưng liên quan origin/authority nếu mở rộng network stack.

## Slint / Rust UI / local library

- Slint 1.6 Rust API  
  `https://docs.rs/slint/1.6.0/slint/`  
  Trạng thái: cần xác minh `Window`, `PopupWindow`, globals, event loop, DPI/owner behavior.

- Slint documentation portal  
  `https://slint.dev/docs`  
  Trạng thái: cần đối chiếu version 1.6 cụ thể.

- `tray-icon` crate, nếu dùng làm ứng viên  
  `https://docs.rs/tray-icon`  
  Trạng thái: chưa pin version/MSRV/dependency tree trong lượt này.

- `cino-ui0.1.0` local  
  `D:\projects\slint-ui`  
  Trạng thái: thông tin do chủ dự án cung cấp; chưa audit source trong lượt này.

## Browser extension

- Chrome Extensions: Service Workers  
  `https://developer.chrome.com/docs/extensions/develop/concepts/service-workers`  
  Trạng thái: cần xác minh hành vi MV3 hiện hành.

- Chrome Extensions: Context Menus API  
  `https://developer.chrome.com/docs/extensions/reference/api/contextMenus`  
  Trạng thái: manual send candidate.

- Chrome Extensions: Downloads API  
  `https://developer.chrome.com/docs/extensions/reference/api/downloads`  
  Trạng thái: auto intercept, quyền nhạy cảm, hoãn.

- Chrome Extensions: Native Messaging  
  `https://developer.chrome.com/docs/extensions/develop/concepts/native-messaging`  
  Trạng thái: cần kiểm tra registration Windows; có xung đột no-registry tiềm tàng.

- Chrome Extensions: Declare permissions  
  `https://developer.chrome.com/docs/extensions/develop/concepts/declare-permissions`  
  Trạng thái: cần áp quyền tối thiểu.

- MDN WebExtensions: Downloads  
  `https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/API/downloads`  
  Trạng thái: Firefox khác Chrome, không copy assumption.

- MDN WebExtensions: Native messaging  
  `https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/Native_messaging`  
  Trạng thái: cần kiểm tra manifest/location trên Windows.

- MDN WebExtensions: `runtime.sendNativeMessage`  
  `https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/API/runtime/sendNativeMessage`  
  Trạng thái: cần test Firefox-specific behavior.

---

## Kết luận cho Codex

- Giữ stable tối giản: popup confirm có điều kiện, no per-task windows, tray cơ bản, in-app/tray notifications.
- Chưa bật extension mặc định. Nếu làm sau stable, ưu tiên manual send và transport opt-in.
- Native Messaging chỉ khả thi nếu dự án chấp nhận ngoại lệ registry hoặc có cơ chế registration không vi phạm quy ước; cần xác minh lại.
- Loopback HTTP là phương án ít xung đột no-registry hơn, nhưng phải mặc định tắt, token, origin allow-list, idempotency, rate limit, bind loopback.
- Không hỗ trợ cookie/auth/referer tự động ở stable.
- `cino-ui` có thể giúp giảm code nhưng phải audit Slint 1.6 compatibility, registry, event loop, system registration trước khi bật. Flyout chưa production-ready.
- Mọi ngân sách CPU/RAM/chunk/concurrency chỉ là điều kiện đo, chưa phải acceptance budget.