# Phân công mở rộng — Garen có Windows VM

2026-11-05. Owner yêu cầu phân chia công việc và tăng trách nhiệm Garen; owner sẽ
cấp Windows VM. Đây là authorization phân công, không phải bằng chứng VM đã có
hoặc agent đã bắt đầu. Qwen acknowledgment không phải validation mới của API.
Nguồn trạng thái: notes GitHub mới nhất; một người sửa source tại một thời điểm.

## Vai trò

| Agent | Chịu trách nhiệm | Độc lập review |
|---|---|---|
| Codex | Kiến trúc/integration; network pool/dual-stack/range safety; IPC transaction/ACL; updater trust/stage/recovery | Darius; Qwen phản biện contract khi có câu hỏi cụ thể |
| Garen | UI responsive, category, tray/lifecycle/popup, extension frontend/adapters; packaging/update UI; VM builds/tests/fixtures | Darius review code/Windows evidence; Codex rà invariant tích hợp |
| Darius | Review độc lập, kiểm chứng lại case rủi ro, quyết định PASS/FAIL/NOT RUN theo phạm vi thực chạy | Nếu Darius sửa code: Codex review phần đó; không tự duyệt code mình sửa |
| Qwen | Research/rebuttal có evidence, giải quyết API/contract gaps được chỉ định | Không quyền merge/QA sign-off hoặc quyết định thay owner |
| Owner | Product defaults/quyền hệ thống/phạm vi release, cung cấp VM | Duyệt quyết định sản phẩm còn mở |

Garen có VM không còn bị mặc định “GitHub-only không cargo” sau khi preflight
chứng minh quyền truy cập/build/GUI thực tế. Trước đó các ca Windows vẫn NOT RUN.
Tự test được không thay thế independent review; không cần Darius build lại mọi
thứ chỉ để lặp báo cáo nếu bằng chứng tương ứng đủ và có thể tái hiện.

## Trình tự và ownership

0. Garen có thể làm VM preflight/read-only inventory ngay khi VM được cấp, không
   sửa Windows security/privacy settings hoặc repo source. Darius tiếp tục review
   U1 local 0a41cca nếu chưa làm. Codex giữ U1 frozen, không code thêm đồng thời.
1. U1 source hiện chỉ local D:\projects\UDM\udm, chưa push/merge. Trước khi Garen
   sửa UI dựa U1, Codex/Darius phải bàn giao baseline có thể truy cập qua GitHub
   hoặc owner cung cấp source bundle hợp lệ. Không giả định branch remote đã có,
   không tự dựng lại patch từ screenshot. Quyền push source vẫn theo owner;
   docs-sync permission không tự mở rộng thành source/tag/release permission.
2. Khi baseline rõ và reviewer trả ownership, Garen claim trong note: branch,
   base SHA, task, trạng thái tree và phạm vi files. Chỉ một source writer. Làm
   G1 → G2 → G3 theo các package dưới; mỗi package có review/handoff riêng.
3. Trong lúc Garen sửa source, Codex/Qwen có thể đọc/review/thiết kế; không cùng
   sửa GUI/state/config. Khi Codex nhận package engine/IPC/updater, Garen bàn giao
   và chuyển sang chạy fixture/docs/read-only review. VM không mặc định tạo quyền
   hai writer song song lên cùng source hoặc shared build dir.
4. Chỉ chuyển package tiếp khi acceptance/blockers được ghi rõ. Không tự merge,
   source push, ký/publish/tag/đổi visibility/cài cert/bật startup nếu chưa có
   authorization tương ứng. No torrent, telemetry/admin/services/scheduled task.

## Package phân cho Garen

| ID | Phạm vi | Điều kiện / bàn giao |
|---|---|---|
| G0 | VM readiness và baseline fixture | Theo garen-windows-vm-preflight; không nhận PASS từ máy khác |
| G1 | Responsive toolbar: resize/Clear finished và UI copy alignment | Dựa U1 đã bàn giao; Darius UI gate trước đây vẫn bắt buộc |
| G2 | Category rule/settings/path preview + engine adapter theo contract | Codex chốt route/explicit-dest/.part trước sửa task path; Darius test Windows paths |
| G3a | Tray theme + menu summary file/status/speed, settings lifecycle | Chốt mechanism/API và product defaults trước bật; không bỏ yêu cầu dark/light |
| G3b | Một popup active downloads + startup option | User gesture, bounded model/timer; HKCU startup disclosure/opt-in; no silent enable |
| G4 | Chrome MV3 + Firefox extension UI/background/permissions/exclusions | Chỉ sau Codex đóng băng IPC/transaction schema; auto capture crash recovery phải test |
| G5 | Native Messaging framing/registration adapter, không sở hữu engine DB | Codex chịu trách nhiệm IPC/ACL/durable handoff; exact browser IDs và owned HKCU entries |
| G6 | Update UI/settings/check-status adapter, EN/VI/cancel/defer | Gắn updater service contract Codex; không tự viết verifier hoặc checksum-only auto-install |
| G7 | Inno installer + NSIS migration + CI artifacts/version/changelogs | Đọc supplied skill/UDM contract; dry-run, no publish; no admin, preserve data |
| G8 | Controlled network/HTTP fixture harness và benchmark raw data | Theo thiết kế Codex; correctness vs WAN performance tách; không thay routing/firewall máy user |

Garen được tự chỉnh lỗi triển khai trong các package đã claim và có thể verify.
Nếu thay schema/path lifetime, IPC trust, WinTrust hoặc concurrent range writer,
đưa design delta cho Codex trước; không mở rộng engine architecture trong GUI PR.

## Package Codex giữ chính

- N1: baseline H3/pool metrics + single-flight/lifetime, bounded resource policy.
- N2: origin/endpoint/proxy-safe dual-stack connection selection/fallback.
- N3: opt-in multi-family/mixed protocol range assignment/fencing/checkpoints;
  chỉ sau proof same representation + benefit, không ship chỉ vì connect được.
- I1: browser handoff prepare/commit/abort/query/expiry/crash recovery và native
  host→GUI IPC ACL/single coordinator. IDs opaque string, no stdout diagnostics.
- U2: authenticated update metadata/publisher policy, held staging identity,
  checkpoint/restart/readiness/rollback/cleanup và coupled components contract.

Các package trên chưa tự bắt đầu code khi Garen đang writer; đây là responsibility
map. Defaults/budgets chưa có evidence không được tự đặt thành production policy.

## Darius review quy mô hợp lý

Mỗi handoff dùng đúng commit/candidate/hash/config và logs gắn version. Review
code/invariants trước; tái hiện case trọng yếu và mẫu GUI đúng matrix. Garen VM
chạy phần kiểm thử routine; Darius không chỉ ký lại tổng số test. Darius cần ghi
VM limitations rõ: multi-monitor/DPI/IPv6/clean install unavailable → NOT RUN,
không suy PASS toàn Windows 11. Final release gate chỉ trên commit/artifacts cuối.

## Decisions vẫn pending

- Lifecycle defaults: close-to-tray ON và minimize/startup/start-minimized OFF
  mới là proposal. Không lấy phân công mới làm owner approval của defaults.
- Menu dark/light + file/status/speed là yêu cầu; native fallback không tự cho
  phép bỏ hoặc hoãn. Mechanism có API evidence/runtime QA trước adoption.
- Publisher pin/signing/timestamp/revocation, component upgrade policy chưa chốt.
- Multi-IP/mixed transport ship scope chỉ sau baseline/proof; không hứa cộng đôi.

Bằng chứng bàn giao bắt buộc: commit/base/files, implemented vs deferred, test
commands/exit codes, environment, screenshots reviewed, raw benchmark nếu có,
candidate SHA256, remaining risks, next writer. Tất cả actionable notes lên repo
private; list private MD mới trong cleanup manifest. Owner chuyển phiếu thủ công.
