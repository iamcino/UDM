# Qwen — nghiên cứu tính năng trước release, ngày 2026-11-05

Scope mới được người dùng yêu cầu: extension Chrome/Firefox tự bắt download,
category subfolders, updater giống Yeager, app-release-installer và so tính năng.
Không lặp các vòng popup/tray/Slint đã đóng. UDM hiện Slint 1.18.1 (đã merge),
Windows 11 x64 first; tray-icon đang dùng, không cần nghiên cứu lại nâng Slint.
Chỉ nghiên cứu/phản biện, không code hoặc thay repo; Garen/Darius có tasks riêng.

## Các quyết định đã chốt, không hỏi lại

Extension bật → tự capture, có domain/file exclusions. HTTP(S) URL giao engine;
H3/H2/H1 do engine chọn. Không torrent/magnet/P2P, không telemetry. Người dùng
chấp nhận Registry với giải thích: ngoại lệ HKCU installer/uninstaller/native
host, opt-in browser setup, runtime không admin/service. Không lén đăng ký portable.

## 10 câu hỏi trọng tâm

1. Chrome MV3 và Firefox hiện cho phép tự bắt ở event nào? Phân biệt download
   thực với hyperlink navigation và webRequest. Có thể pause trước khi body ghi
   bao nhiêu? Không hứa chặn tuyệt đối 0 byte. Trả sequence pause→validate→durable
   ACK→cancel, timeout/failed/retry/complete-before-ACK fallback. Tránh browser và
   UDM tải đồng thời hoặc mất download. Nêu capability theo browser/version.
2. Native Messaging host hai browser: HKCU keys, Chrome allowed_origins vs Firefox
   allowed_extensions, framing/size, stdout chỉ protocol, host lifecycle/MV3 worker
   suspension; IDs dev/store và signing/distribution. So host→GUI named pipe ACL
   theo user với host tự mở DB (GUI giữ lock): chỉ một coordinator sở hữu engine.
3. IPC contract: request/version/capabilities, opaque string u64 task ID, idempotency
   key atomically bound payload/task, durable ACK sau commit, same-key-different-
   payload reject, retry sau crash/ACK loss. URL scheme supported do engine công bố;
   không shell spawn URL/path. Giới hạn payload/rate/time, no cookie/auth capture.
4. Exclusion và privacy: domain matching, extensions/size/method/Content-Disposition,
   signed URL/query redaction, POST/blob/data/DRM/session/range-required/private URLs,
   danger verdict, incognito mặc định không capture. Trường hợp nào browser giữ?
   Không cần thu host_permissions toàn web nếu downloads events đủ; giải thích
   permission nào thực sự cần, không đoán Chrome/Firefox giống nhau.
5. Registry disclosure EN/VI: giải thích “kết nối trình duyệt”, quyền user-level,
   key do UDM sở hữu, enable/disable/uninstall và portable tự chọn. Không gọi
   runtime registration là Registry nếu API chỉ tạo window/message callback.
6. Category: phản biện contract Garen đính kèm, đặc biệt metadata filename đến muộn,
   explicit destination precedence, .part ownership/resume, longest suffix, root
   containment/reparse, language-stable folders, collisions. Không sửa engine
   transport/schema để thiết kế một hệ thống tags toàn diện.
7. Updater UX như Yeager nhưng trust mạnh hơn: HTTPS+SHA256 chưa xác thực publisher
   độc lập. Đối chiếu Authenticode/pin/TSA/key rotation/offline với signed manifest
   nếu là alternative; không tự chọn fallback unsigned hoặc cài root cert. Nêu
   yêu cầu khóa công khai/policy còn thiếu mà Codex phải chốt, không xin private key.
8. Cập nhật khi downloads đang chạy: user consent/defer, checkpoint before restart,
   bare EXE vs installed bundle có CLI/native host/schema version, same-volume stage,
   file identity/TOCTOU, restart readiness/rollback/backup cleanup sau success. Không
   xóa backup chỉ vì CreateProcess thành công. Repo private không nhúng token client.
9. app-release-installer: đánh giá UDM từ NSIS sang Inno Setup, AppId cố định, HKCU,
   upgrade/uninstall từ bản NSIS, data retention, one Cargo version, VERSIONINFO,
   tag consistency, EN/VI changelogs, bare EXE/ZIP/installer/SHA256SUMS/notices,
   sign-first-hash-last. Dry-run không publish, không admin, không change security.
10. So IDM/FDM/Neat và tối đa một app phù hợp khác qua primary sources hiện hành:
    category+capture+scheduler+rate-limit+expired-link recovery+batch. Chọn tối đa
    3 feature bổ sung ưu tiên theo speed/stability/privacy/RAM, tradeoff và khả
    năng dùng engine hiện có. Không đưa torrent/video DRM/cloud sync vào scope.

## Input/source access

User có thể gửi 3 file: phiếu này, garen-category-subfolders-task và
app-release-installer-contract-2026-11-05.md. Skill snapshot ở cùng review-artifacts.
Nếu không truy cập private repo, ghi UNAVAILABLE, yêu cầu excerpt cụ thể, không
lại viết báo cáo dài toàn UNKNOWN. Nguồn official browser/Microsoft/Slint đúng
phiên bản; phân biệt DIRECT VERIFIED / PROVIDED EVIDENCE / INFERENCE / NOT RUN.
Mỗi claim quan trọng có deep-link và ngày thật sự mở nguồn.

## Output

Decision matrix Chrome/Firefox; sequence handoff/fallback; minimal permissions;
category risk deltas; updater trust/transaction gates; skill gap table; tối đa
3 feature recommendations + 3 câu cần owner chốt. Không code. Không tự chạy QA
thay Darius, không publish/store submission, không tạo tài khoản/cert/registry.
