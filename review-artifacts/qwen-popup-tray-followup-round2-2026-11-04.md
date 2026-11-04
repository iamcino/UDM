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
Baseline hiện tại là Rust + Slint 1.6 software renderer; mục E dưới đây được người dùng bổ sung để nghiên cứu nâng lên 1.18.1, chưa cho phép migration. Giữ no-registry/admin/services/telemetry.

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

- Phần popup/tray khoảng 1.500–2.000 từ; mục E bổ sung tối đa khoảng 1.200 từ. Không lặp nguyên bản vòng 1.
- Bảng claim/evidence/version/status: DOC-VERIFIED / SOURCE-VERIFIED / INFERENCE /
  UNKNOWN; runtime luôn NOT RUN nếu bạn không thực sự chạy.
- Mỗi kết luận quan trọng có deep-link primary và ngày thực sự mở/kiểm tra.
  Không dùng danh mục URL “cần đối chiếu” làm bằng chứng hoàn tất nghiên cứu.
- Phân biệt registry persistence với process/window registration và no-admin.
- Không benchmark giả, không budget RAM/CPU tự đặt, không đề nghị đổi framework,
  engine, schema, helper runtime hoặc roadmap để giải quyết vấn đề chưa xác minh.
- Tối đa 3 quyết định cần Codex/chủ dự án chốt. Trả lời bằng tiếng Việt sạch.

## E. Bổ sung theo yêu cầu người dùng — nâng Slint 1.6.0 → 1.18.1?

Mục này là ngoại lệ nghiên cứu được người dùng yêu cầu ngày 2026-11-04, thay thế
ràng buộc không xét nâng Slint trong phiếu cũ. Chưa nâng dependency, chưa sửa code
và không làm gián đoạn Garen/Darius đang triển khai/review baseline hiện tại.

Codex đã mở release chính thức 1.18.1 ngày 2026-11-04; release page đánh dấu Latest.
Changelog ghi 1.18.1 là patch sửa lỗi/crash; có sửa winit blank startup khi software
rendering. Đây là động lực để đánh giá, không phải bằng chứng UDM hết lỗi hoặc
nhanh/nhẹ hơn. Cargo.lock của UDM đang resolve Slint nội bộ 1.6.0; Cargo.toml ghi
version "1.6.0" là range semver, không được nhầm với exact pin "=1.6.0".

E1. **Go/no-go và thời điểm:** có nên nâng trước Windows 11 stable, sau stable,
hay chỉ chuẩn bị migration branch sau khi Garen/Darius kết thúc? So lợi ích thực
cho lỗi UDM, tương thích cino-ui 1.18, maintenance và rủi ro invalidating QA hiện
có. Không suy ra “cùng major 1” là source/generated code/UI behavior giống nhau.
Chọn một khuyến nghị có điều kiện và tối đa 3 blocker, không thực hiện migration.

E2. **Toolchain/build:** xác minh MSRV 1.18.1 từ workspace upstream, edition,
Windows x64 MSVC/linker/SDK, winit và software renderer. So rust-version UDM 1.85
với toolchain thực tế từ CI/docs; nếu thiếu ghi UNKNOWN. Liệt kê API/feature đổi
qua các release 1.7–1.18, chỉ chọn thay đổi tác động code hiện có. Kiểm tra license
và nghĩa vụ phân phối từ LICENSE/manifest chính thức, không tự kết luận pháp lý.

E3. **Migration map theo repo:** Cargo.toml GUI + slint-build + Cargo.lock,
build.rs, generated slint_generated.rs, regenerate-slint.ps1/.sh, dual compile
paths, asset/font includes, Windows resources và packaging/CI. Pin đồng bộ runtime,
compiler/generator theo version thích hợp; không dùng generated code 1.6 với
runtime mới. Giữ UTF-8/relocatable includes. Nêu phần bắt buộc sửa, phần cần test,
phần giữ nguyên; không gửi patch hay chạy cargo update tràn toàn bộ dependency.

E4. **cino-ui và hành vi UI:** có thể giảm adapter 1.6 nào, delta UDM nào vẫn
phải giữ? Audit imports/exports, global bindings, TextField/IME/EN-VI, model/key
modifiers, popup/dialog/focus/owner, table/list virtualization, sizing/DPI và
window lifetime. Đừng xóa các workaround cũ chỉ vì version mới; cần nguồn hoặc
ca tái hiện. Không bật Rust helpers, frameless chrome/system-theme cùng migration.

E5. **Tray tích hợp Slint 1.18:** manifest upstream có feature system-tray và
nhắc SystemTrayIcon. Xác minh chính xác capability/API/platform implementation
ở tag 1.18.1, menu, click/keyboard, Explorer restart, thread/lifetime, no-registry,
software backend và API còn experimental không. So ứng viên tích hợp này với
hai ứng viên câu 2; có giúp bỏ dependency/bridge riêng không? Không mặc định đủ
production chỉ vì feature tồn tại. Kiểm tra default-features=false, compat
features, tránh vô tình bật GPU/Qt/debug MCP/test server/live preview.

E6. **Acceptance và rollback:** đề xuất A/B cùng workload trên release binaries
1.6 baseline vs 1.18.1 candidate: idle CPU/private bytes/working set, handles,
startup, large list/scroll, IME/focus, EN-VI×dark-light, DPI/resize và hidden/tray.
Không đoán mức cải thiện hoặc đặt budget tùy ý. Nêu cách lưu baseline, branch
migration cô lập, checkpoint dependency/generated code đồng bộ, rollback atomic
và điều kiện stop/go. Chỉ đề xuất ca migration khác biệt; QA đang làm vẫn thuộc
Darius, không yêu cầu chạy lại ngay khi chưa có candidate được duyệt.

Nguồn khởi điểm (Codex mở 2026-11-04; Qwen phải kiểm tra lại phần mình dùng):
- [Release v1.18.1](https://github.com/slint-ui/slint/releases/tag/v1.18.1)
- [Changelog đúng tag](https://github.com/slint-ui/slint/blob/v1.18.1/CHANGELOG.md)
- [Rust API manifest/features đúng tag](https://github.com/slint-ui/slint/blob/v1.18.1/api/rs/slint/Cargo.toml)
- [Workspace manifest để kiểm tra MSRV](https://github.com/slint-ui/slint/blob/v1.18.1/Cargo.toml)

Đầu ra riêng mục E: bảng 1.6 → 1.18.1 theo hạng mục, go/no-go/timing, blockers,
versioned evidence và danh sách file cần thay khi được duyệt. Không gọi thử nghiệm
là PASS khi chưa build/chạy. Đây là nghiên cứu nâng cấp, không phải lệnh nâng cấp.
