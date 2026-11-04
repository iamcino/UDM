## Ghi chú nguồn

- Repo files được yêu cầu: `UDM-INTEGRATION.md`, `note_for_agents.md`, `Cargo.lock` đầy đủ: **UNAVAILABLE** trong lượt này. Chỉ dùng tóm tắt lockfile đã cung cấp trước đó: Slint 1.6.0, Tokio 1.54.1, reqwest 0.13.5, quinn 0.11.12, h3 0.0.8, redb 4.4.0.
- Không giả định đọc được `D:\projects\slint-ui`.
- Runtime tests: **NOT RUN**.
- DOC-VERIFIED: chỉ dùng cho nội dung đã có trong Knowledge Base lượt này.
- UNKNOWN: chưa có excerpt/source được kiểm tra trong lượt này.

---

# 1. Sửa phát biểu vòng 1

| Claim dễ gây nhầm | Phát biểu sửa | Primary source cần/đã kiểm | Status | Tác động quyết định |
|---|---|---|---|---|
| “Tray cần Registry” | Registration của tray icon là đăng ký runtime với shell qua API, không đồng nghĩa persistent Registry. Tuy nhiên toast/AUMID/native messaging có thể liên quan Registry. | `Shell_NotifyIconW`; toast/AUMID docs | UNKNOWN | Không tự kết luận vi phạm no-registry chỉ vì tạo tray; phải tách API registration khỏi Registry persistence. |
| “Tooltip là thông báo” | Tooltip là văn bản thụ động khi hover; không phải push notification, không bảo đảm user thấy. | `Shell_NotifyIconW` tooltip/info docs | UNKNOWN | Không dùng tooltip thay toast/banner. Fallback vẫn là in-app state hoặc tray menu. |
| “Extension lấy `linkUrl` hay `srcUrl` như nhau” | Trong Chrome context menu, `linkUrl` và `srcUrl` là hai trường khác nhau theo loại đối tượng được click. | Chrome `contextMenus` onClickData docs | UNKNOWN | Chỉ đính chính: extension sau stable phải chọn trường có chủ đích; không thiết kế thêm. |
| “Chrome Windows native host không cần Registry” | Trên Windows, native messaging host thường yêu cầu đăng ký qua Registry theo tài liệu Chrome; cần xác minh exact key/path. | Chrome Native Messaging docs | UNKNOWN | Native Messaging mâu thuẫn rõ với no-registry; không mặc định cho stable. |
| “EXE resource icon là file association” | Icon nhúng trong PE resource không đồng nghĩa file association hay Explorer icon do Registry/ProgID điều khiển. | Win32 icon resources; file association docs | UNKNOWN | Accent động không được hứa thay đổi pinned/Explorer/file association; chỉ xét tray/window nếu API cho phép. |

---

# 2. Tray khả thi với stack hiện có?

| Tiêu chí | Ứng viên A: trực tiếp Windows API | Ứng viên B: crate tray được pin |
|---|---|---|
| Phiên bản | `windows-sys`/`windows` chưa có trong lockfile tóm tắt | Crate ví dụ `tray-icon`: version UNKNOWN |
| MSRV | UNKNOWN | UNKNOWN |
| License | UNKNOWN, cần manifest | UNKNOWN, cần manifest |
| Dependency Windows features | Cần audit: Shell, WindowsAndMessaging, Foundation | Có thể kéo menu/platform crates; UNKNOWN |
| Thread affinity | Callback window cần thread pump message; có thể UI thread hoặc hidden message thread | UNKNOWN; cần source audit |
| Menu dependency | Có thể tự tạo menu Win32 hoặc dùng Slint overlay; UNKNOWN | Có thể kèm menu crate; UNKNOWN |
| Nhận event | `WM_USER`/callback message, `TaskbarCreated` | UNKNOWN |
| Đưa callback về Slint | Cần kênh/dispatch an toàn; Slint 1.6 cross-thread API UNKNOWN | UNKNOWN |
| Lifetime/drop | Phải `NIM_DELETE`, destroy HICON/window đúng thứ tự | UNKNOWN |
| Explorer restart | Phải xử lý `TaskbarCreated` | UNKNOWN nếu crate không chứng minh |
| Cargo.lock đối chiếu | Không có tray crate trong tóm tắt | Không có version pin |

Khuyến nghị có điều kiện: ưu tiên trực tiếp Windows API nếu Codex xác minh được tích hợp message pump/dispatch với Slint 1.6 và không thêm Registry/admin. Crate pin chỉ được chọn sau khi có source audit exact version. Không prototype, không benchmark.

---

# 3. Message loop nào thực sự cần?

| Phương án | Bảo đảm từ source | Rủi ro | CPU wakeup | Chưa biết |
|---|---|---|---|---|
| GUI runtime thứ hai | Không cần thiết; không có DOC-VERIFIED cho UDM | Trùng event loop, khó shutdown | Có thể tăng | Không khuyến nghị |
| Win32 pump trên UI thread | Nếu Slint/winit đã pump message trên UI thread, có thể gắn callback window | Blocking UI, deadlock nếu callback gọi engine đồng bộ | Thấp nếu message-driven | Slint 1.6 có expose HWND/message hook không: UNKNOWN |
| Hidden-window/message thread chuyên dụng | Không phải GUI runtime thứ hai; chỉ pump Win32 messages | Shutdown ordering, thread leak, cross-thread UI update | Chỉ khi có message | API dispatch về Slint 1.6: UNKNOWN |
| Dispatch về Slint | Cần API thread-safe update UI | Mất order nếu channel không kiểm soát | Theo update | `invoke_from_event_loop` hoặc tương đương ở 1.6: UNKNOWN |

Kết luận: tray cần một Win32 message pump somewhere. Không cấm mọi thread/pump. Phương án an toàn về kiến trúc là hidden message thread chuyên dụng, miễn là shutdown có thứ tự và callback không block engine.

---

# 4. Popup tối thiểu dùng API Slint 1.6 nào?

| Phương án | Ưu | Nhược/Bằng chứng thiếu | Khuyến nghị |
|---|---|---|---|
| Inline confirmation trong main window | Dùng Theme/Lang/TextField đã tích hợp; không thêm window semantics | Chiếm layout; cần test DPI/resize | Nên cho stable |
| Một dialog tái sử dụng | Tách ngữ cảnh xác nhận | Escape/focus/owner/modal/multi-monitor trên Slint 1.6 chưa DOC-VERIFIED | Chỉ dùng nếu cino Dialog snapshot được xác minh |
| `PopupWindow` Slint | Hợp popover nhẹ | Modal/owner/DPI/keyboard chưa xác minh | Không mặc định cho confirmation |
| Window per task | Linh hoạt | Tăng RAM/CPU/focus/taskbar | Không |

Nguồn exact API Slint 1.6 cho Escape/focus/hide/owner/DPI: **UNKNOWN** trong lượt này. Fallback: nếu `cino-ui` Dialog không có trong snapshot được truy cập, dùng inline confirmation. Paste URL không tự tạo task; chỉ thêm sau action Add/confirm rõ ràng.

---

# 5. Tooltip/balloon/toast khác nhau ra sao?

| Cơ chế | Mục đích | Activation | Identity/registration | Registry | Portable Win11 limitation |
|---|---|---|---|---|---|
| Tooltip | Hover text thụ động | Không | Tray icon runtime | Không suy ra có | Không phải thông báo đẩy |
| Balloon | Bubblelegacy từ tray icon | Shell hiển thị | Có thể cần tray icon | UNKNOWN | Không bảo đáng tin cậy/consistent |
| Toast | Notification center | Có thể click/activate | Thường cần AUMID/app identity | Có thể liên quan shortcut/registry | Chưa chứng minh no-registry;defer |

Nguồn Microsoft cho từng loại: UNKNOWN trong lượt này, trừ nguyên tắc chung không tự đổi chính sách. Khuyến nghị: stable dùng in-app banner/tray menu state; tooltip chỉ là trạng thái thụ động. Native toast hoãn.

---

# 6. Vòng đời Close/Minimize/Exit và click tray

Đây là proposal, không phải quyết định đã phê duyệt.

| Hành động | Default đề xuất | Fallback an toàn |
|---|---|---|
| Close window | Nếu tray tạo thành công: hide to tray | Nếu tray fail: minimize to taskbar, không ẩn mất truy cập |
| Minimize | Minimize thường | Không tự hide nếu chưa có setting |
| Exit | Graceful shutdown, bảo toàn checkpoint | Luôn khả dụng qua menu/window |
| Tray left click | Show/restore/focus nếu hidden; nếu visible thì raise, không hide | Không toggle ẩn |
| Tray double click | Cùng nghĩa left click: show/raise | Tránh double-toggle làm cửa sổ biến mất |
| Tray right click | Mở menu | Nếu menu fail, show window |

Shutdown contract chỉ yêu cầu kết quả: không mất persisted checkpoint, không completed thiếu byte, không ghost task. Không sửa engine/DB ordering trong phiếu này.

---

# 7. Accent icon giới hạn ở đâu?

| Bề mặt | API khả dĩ | Giới hạn | HICON ownership/cleanup | DPI/high contrast fallback | Status |
|---|---|---|---|---|---|
| EXE resource | Icon nhúng PE | Static, không runtime accent | OS/resource, không cleanup app | Nhiều size trong `.ico` | UNKNOWN |
| Window | `WM_SETICON`/class icon | Alt+Tab/thumbnail có thể cache | App owns HICON thay thế | Load size theo DPI; monochrome | UNKNOWN |
| Running taskbar | Theo window identity/icon | Không bảo đảm live update | Phụ thuộc window | Fallback static | UNKNOWN |
| Pinned shortcut | `.lnk` icon/shell cache | Không cập nhật đáng tin runtime; có thể cần sửa shortcut/registry | Không thuộc app runtime | Static neutral | UNKNOWN |
| Tray | `Shell_NotifyIconW` add/modify | Phụ thuộc shell/DPI/theme | App owns HICON; delete/destroy đúng | 16/24 px, monochrome | UNKNOWN |

Không hứa dynamic accent cho pinned/Explorer/file association. Không animation/polling nền.

---

# 8. Điểm cần chứng minh trước code

| # | Acceptance case | Precondition | Action | Expected | Evidence |
|---:|---|---|---|---|---|
| 1 | Tray tạo và Explorer restart | App chạy, tray OK | Kill/restart Explorer | Icon/menu khôi phục | Screenshot/log, no admin/registry |
| 2 | Tray click contract | Tray OK | Left/right/double click | Show/raise/menu, không hide nhầm | UI event log |
| 3 | Inline popup Escape | URL paste, chưa Add | Escape | Không tạo task, focus trả về | DB task count, screenshot |
| 4 | Dialog fallback | cino Dialog không xác minh | Mở confirmation | Không modal vô hình khi hide/tray | Video/manual log |
| 5 | Tooltip không thay notification | Task completed | Hover tray | Tooltip state, không giả toast | Screenshot/log |
| 6 | Accent icon update | Settings accent change | Đổi accent | Tray/window cập nhật hoặc tài liệu hóa giới hạn; no leak | Handle count/screenshot |

Codex cần cung cấp excerpt tối thiểu: Slint 1.6 docs/source cho event loop/cross-thread update, `cino-ui` integration snapshot, Cargo.lock exact, Microsoft `Shell_NotifyIconW`/tooltip/toast/AUMID, Chrome native messaging/contextMenus nếu nhắc extension.

---

# E. Nâng Slint 1.6.0 → 1.18.1?

## E1. Go/no-go và thời điểm

Khuyến nghị: **không nâng trước Windows 11 stable**. Chỉ chuẩn bị migration branch sau khi Garen/Darius kết thúc QA baseline.

Lý do:
- Release 1.18.1 là patch sửa bug/crash: DOC-VERIFIED từ release page, checked 2026-11-04.
- Lợi ích có thể có cho startup/software rendering, nhưng chưa chứng minh áp dụng đúng lỗi UDM: UNKNOWN.
- Nâng major/minor trong cùng line 1.x vẫn có thể đổi API/generated code/behavior: INFERENCE.
- Risk invalidating QA hiện hữu cao hơn benefit trước stable.

Blocker tối đa:
1. Xác minh breaking/behavior delta 1.6 → 1.18.1 cho API UDM đang dùng.
2. Xác minh cino-ui snapshot tương thích 1.18.1 và generated code đồng bộ.
3. Xác minh tray/popup/event loop/software renderer không regress.

## E2. Toolchain/build

| Hạng mục | Trạng thái | Cần kiểm |
|---|---|---|
| MSRV 1.18.1 | UNKNOWN | Workspace `Cargo.toml` tại tag |
| UDM rust-version 1.85 | Theo người dùng cung cấp | CI/docs thực tế |
| Windows x64 MSVC/SDK | UNKNOWN | CI matrix/upstream docs |
| winit/software renderer fix | Release page chỉ nói patch bugs/crashes | Changelog exact entry |
| License/phân phối | UNKNOWN | LICENSE/manifest chính thức |
| API/feature 1.7–1.18 | UNKNOWN | Changelog + docs.rs tag |

Không tự kết luận pháp lý. Không dùng docs latest để chứng minh tag 1.18.1.

## E3. Migration map theo repo

| Hạng mục | Bắt buộc sửa | Cần test | Giữ nguyên |
|---|---|---|---|
| GUI `Cargo.toml` + `slint-build` | Pin đồng bộ runtime/compiler/generator candidate | Build clean | Engine deps |
| `Cargo.lock` | Chỉ update Slint-related nếu được duyệt | Reproducible lock | Không `cargo update` tràn |
| `build.rs` / regenerate script | Regenerate generated code bằng compiler 1.18.1 | Diff generated | Script structure |
| `slint_generated.rs` | Thay bằng bản sinh đúng version | Compile/run | Không dùng generated 1.6 với runtime mới |
| Asset/font includes | Kiểm tra path/UTF-8/relocatable | Packaging | Font pipeline |
| Windows resources | Chỉ nếu icon/API thay đổi | exe icon | Không đổi logo |
| Packaging/CI | Toolchain/SDK nếu MSRV yêu cầu | Artifact build | Release signing process |

## E4. cino-ui và hành vi UI

- Có thể giảm adapter 1.6 nếu cino-ui nhắm 1.18, nhưng không xóa workaround cũ khi chưa có ca tái hiện.
- Audit: imports/exports, global bindings, TextField/IME/EN-VI, model/key modifiers, popup/dialog/focus/owner, table/list virtualization, sizing/DPI, window lifetime.
- Không bật Rust helpers, frameless chrome, system-theme cùng lúc migration.
- Status các mục trên: UNKNOWN cho tới khi có excerpt `UDM-INTEGRATION.md` và source cino-ui.

## E5. Tray tích hợp Slint 1.18

- Người dùng/Codex nêu upstream có feature `system-tray` và `SystemTrayIcon`: chưa DOC-VERIFIED trong lượt này.
- Cần kiểm tại tag 1.18.1: API stability, menu, click/keyboard, Explorer restart, thread/lifetime, no-registry, software backend, experimental flags.
- Nếu đủ chín, có thể thay ứng viên crate/direct bridge; nhưng không mặc định production chỉ vì feature tồn tại.
- Kiểm `default-features=false`, tránh bật GPU/Qt/debug MCP/test server/live preview ngoài ý muốn.

## E6. Acceptance và rollback

A/B candidate chỉ khi có binary được duyệt:
- idle CPU/private bytes/working set, handles, startup;
- large list/scroll, IME/focus;
- EN-VI × dark/light;
- DPI/resize;
- hidden/tray.

Không đoán mức cải thiện, không đặt budget. Rollback: branch cô lập, lưu baseline lock/generated/build artifacts, checkpoint đồng bộ dependency/generated code, revert atomic. Stop/go: build fail, crash startup, regress tray/popup, cino-ui mismatch, API delta chưa rõ.

## Bảng 1.6 → 1.18.1

| Hạng mục | 1.6.0 hiện tại | 1.18.1 candidate | Status |
|---|---|---|---|
| Release type | Baseline | Patch bug/crash | DOC-VERIFIED release page |
| Software rendering startup | Chưa rõ lỗi UDM | Có thể liên quan fix winit blank startup | UNKNOWN |
| MSRV | UDM có thể 1.85 theo user | UNKNOWN upstream | UNKNOWN |
| Generated code | 1.6 compiler | Phải regen 1.18.1 | INFERENCE |
| cino-ui | Snapshot adapter 1.6 | Nhắm 1.18 theo user | UNKNOWN source |
| Tray | Chưa tích hợp production | Có thể có system-tray feature | UNKNOWN |
| QA impact | Baseline Darius/Garen | Có thể invalidate | INFERENCE |

---

## Tối đa 3 quyết định cần Codex/chủ dự án chốt

1. Tray stable: cho phép direct Windows API với hidden message thread sau audit, hay chờ crate pin được xác minh?
2. Close/Minimize default: chấp nhận proposal hide-to-tray khi tray OK, hay giữ minimize cho tới khi có phê duyệt sản phẩm?
3. Slint 1.18.1: chỉ lập migration branch sau stable, hay hoãn hoàn toàn đến sau Windows 11 stable?