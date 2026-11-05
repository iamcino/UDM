# Darius — review Codex U1 UI alignment/copy

2026-11-05. Review bản sửa screenshot mới, không phải release approval.
Source local checkout: D:\projects\UDM\udm, branch fix/ui-alignment-copy-20261105,
commit 0a41cca2499926513484eb9cc958fd97ee9a7a8d, base main 842ffdc.
Source branch chưa push/merge theo giới hạn authorization source. Tài liệu này
được đồng bộ GitHub để cloud agents biết trạng thái; không giả định branch remote.

## Thay đổi

- ActionButton/Pill label fill bounds và center; compact action dùng 12px.
- Row actions strip 24px được đặt giữa cell 56px, giữ shared column offsets.
- Task Detail header height 28px; state pill trong slot có vertical center.
- KeyValue giữ value trong cell, elide thay vì làm URL/path dài kéo vỡ layout.
- Brand row bỏ private badge; giữ icon/UDM. Bỏ sidebar duplicate speed/counts;
  footer là nguồn số liệu tổng duy nhất, không còn mode technical label.
- Mode ở About dùng câu EN/VI dễ hiểu. Sửa About/Privacy cho đúng HKCU uninstall
  entry đã có trong installer. Chưa nói updater/extension đã được triển khai.
- Regenerate slint_generated.rs. Không sửa engine hoặc original cino-ui library.

## Tác giả đã xác minh

- Slint compile/regenerate + --no-default-features checks: PASS.
- cargo test core + GUI: 74 core + 2 GUI PASS, --locked --offline.
  Lần chạy trong sandbox e2e_checksum timeout; rerun ngoài network sandbox PASS.
- GUI locale tests chạy lại sau copy About cuối: 2 PASS.
- Native MSVC release build no-default-features --locked --offline: PASS.
- Portable fixture debug GUI thực sự quan sát dark/EN, light/VI, paused rows,
  focused Task Detail; native Windows, không Xvfb (Linux headless NOT RUN).
- Evidence local: udm-artifacts/ui-polish-20261105/native-settings-light-vi.jpg
  và native-detail-light-vi.jpg. Không upload screenshot/log/DB vào repo.
- PE provisional build: stack 8 MB, Common-Controls/asInvoker markers checked.
  Final candidate PE cần Darius spot-check, không dùng marker thay security proof.

## Candidate cuối theo source commit

Folder: D:\projects\UDM\udm-artifacts\ui-polish-0a41cca24999
ZIP: udm-artifacts/udm-ui-review-0a41cca24999-portable.zip
ZIP SHA256: 6F122FA237174D503FC4F44DEFC0BA5CCDCA3C56CDBE64409A4691986EB4ACCA
GUI SHA256: F1FA43C79FCB7872834946F69B94CB9023C4017972DED253D8E94646492E9D20
CLI SHA256: 76A33293B5162117FEBD1061AA2D8BE6F3C6F7929DAF2ED8D16DC8FD7ED9CBC4
BUILD.txt phân biệt author checks với independent QA chưa chạy. Gói giữ licenses,
Privacy, portable marker; không ghi đè baseline installer/portable cũ trong dist.

## Một review pass cần làm

Chạy đúng candidate cuối với data riêng, seed qua CLI/local HTTP server, không
mở DB đang dùng hay tải/xóa file cá nhân. Xem dark/light × EN/VI, DPI và normal/
maximized/minimum: logo/name, row actions Running/Paused/Completed/Failed, Task
Detail badge/buttons/close, long filename/URL/path không tràn sang ô bên cạnh,
keyboard/focus và header drag/double-fit không regressed. Copy URL vẫn lấy đủ URL.
About: paragraph mới không cắt/tràn, mode dễ hiểu, HKCU wording đúng và không
hứa browser/update code đã có. Check no lost status info: footer giữ speed/counts.

Chụp ảnh candidate cuối, ghi PASS/FAIL/NOT RUN theo case. Không nhận whole matrix
PASS từ author debug screenshots. Nếu phải sửa code, claim source trước và chỉ
sửa điều có thể verify. Garen C1 đợi handoff/ownership, không cùng sửa source.
Báo cáo vào review-artifacts/, cleanup manifest, notes trên GitHub. Không merge,
source push, tag/release/public nếu chưa có authorization tương ứng.
