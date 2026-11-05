# UDM — tính năng mới trước release (2026-11-05)

Owner yêu cầu tiếp tục phát triển, chưa release/public/tag. Release Gate PASS tại
842ffdc chỉ là baseline cũ; không áp dụng tự động cho các thay đổi sau đây.

## Quyết định mới của người dùng

- Chrome + Firefox: tự bắt download khi extension bật, có danh sách loại trừ.
- Browser chỉ chuyển HTTP(S) engine hỗ trợ. Engine tự thương lượng H3/H2/H1;
  không suy giao thức HTTP từ đuôi file, không chuyển magnet/BitTorrent/P2P.
- Category và tự lưu subfolder là một feature thống nhất, không hai hệ thống.
- Tự cập nhật trải nghiệm giống Yeager; đáp ứng app-release-installer skill.
- Registry được phép có điều kiện: phải giải thích cho người dùng. Giới hạn
  HKCU installer/uninstaller và Native Messaging host registration opt-in.
  Không HKLM, admin, service, scheduled task hay thay cấu hình Windows/browsers.
  Portable không tự đăng ký browser; có bật/gỡ rõ ràng. Chỉ gỡ key UDM sở hữu.
- Không telemetry, không torrent. Đuôi file không chứng minh nội dung an toàn.
- UI: sửa căn hàng/cỡ chữ/actions, bỏ private badge khó hiểu, bỏ số liệu tổng
  trùng sidebar/footer, bỏ per-user install khỏi footer; giải thích mode ở About.

## Thứ tự và trách nhiệm

| Gói | Người thực hiện | Người review | Điều kiện |
|---|---|---|---|
| U1 UI alignment/copy | Codex, branch fix/ui-alignment-copy-20261105 local | Darius | Không sửa engine; review candidate trước tích hợp |
| C1 Category/subfolders | Garen sau claim source | Darius; Codex review route/path/integrity | Đọc garen-category-subfolders-task; không viết đồng thời U1 |
| B1 Browser design + IPC/host | Codex chịu trách nhiệm kỹ thuật, Garen hỗ trợ phần manifest/options sau bàn giao | Darius native + Qwen phản biện contract | Qwen chứng minh browser semantics; IDs/package policy xác định trước đăng ký |
| U2 Updater trust/recovery | Codex | Darius OS integration; Qwen phản biện | Chốt publisher pin/signing; unsigned candidate không auto-install |
| R1 Release installer/workflow | Garen sau bàn giao source | Darius | Theo app-release-installer contract; dry-run không publish |

Đây là phân công đề xuất thực thi theo thứ tự, không bằng chứng các agent đã bắt
đầu. Codex đang sở hữu source U1; agent tiếp theo phải claim sau release ownership.
Qwen chỉ nghiên cứu, người dùng chuyển file thủ công. Không tự gửi tin bên ngoài.

## Product contract

Category opt-in; explicit destination ưu tiên; preview đường dẫn trước Add.
Không di chuyển file Completed cũ, không quét toàn ổ, không thay đường dẫn task
resume khi user đổi rule. Mọi nguồn Add GUI/CLI/browser đi qua cùng engine policy.

Extension có toggle capture và domain/extension exclusions; manual context menu
vẫn có. Không cancel browser trước durable ACK. App offline, host timeout, POST,
blob/data, unsupported auth/session hay method chưa biết thì để browser xử lý.
Không scrape DRM, không thu cookie profile; không bypass browser danger verdict.
Host framing/idempotency/ACL/log redaction phải được review trước implementation.

Updater: có kiểm tra tự động khi user bật; luôn có kiểm tra thủ công. Không cài
im lặng khi đang tải. Trước restart giữ checkpoint, user chọn thời điểm, có
cancel/defer; không coi download checksum là xác thực publisher. Repo private
không nhúng token GitHub vào client. Public update endpoint chưa được bật.

## Rà privacy sau mở rộng

About/docs hiện còn hứa không updater/không Registry/mọi kết nối chỉ do Add; phải
cập nhật cùng feature tương ứng, EN/VI, tests và permissions. Không sửa thành
hứa đã có tính năng trước khi code tồn tại. Đăng ký host và tần suất update cần
consent cụ thể; không prompt admin; uninstall giữ DB/downloads trừ explicit consent.

## Chặn release

Giữ baseline artifacts/hash để so sánh; không ghi đè gói cũ. Sau các gói được
review và merge mới làm một Release Gate trên đúng release commit/artifacts.
Chưa xóa private notes, tạo tag, đổi visibility, ký hoặc publish trong scope này.

## Registry hiện có cần giải thích ngay
Rà packaging/windows/installer.nsi cho thấy baseline NSIS đã ghi entry Uninstall dưới HKCU. U1 sửa lời hứa About/Privacy cho đúng hiện trạng; browser host Registry vẫn chưa tồn tại và chỉ được làm sau consent/disclosure. Không được mô tả baseline installer là hoàn toàn không Registry.

Owner thêm acceptance gate: window resize/native border interactions và Clear finished không được mất/clipped/covered khi toolbar có selection/bulk actions, min-size, DPI, EN/VI hoặc detail panel mở. Xem checklist Darius U1; chưa có code hoặc PASS mới cho gate này.

## Owner enables expanded Garen role
Read agent-work-dispatch-windows-vm-2026-11-05.md for current responsibility map. Owner plans a Windows VM for Garen; after readiness evidence, Garen owns routine local builds/tests and more UI/category/tray/extension/packaging implementation. Codex retains critical engine/IPC/updater architecture and code, Darius independent review. Historical GitHub-only limitations are not permanent, but VM access is not yet verified. No source start/merge/release or defaults approval is inferred from this planning update.
